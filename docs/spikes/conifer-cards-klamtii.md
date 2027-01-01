# Spike: stylized Klamtii conifer cards with tiered all-billboard rendering

- **Branch:** `spike/conifer-cards-klamtii`
- **Base:** `spike/conifer-billboards` @ `306b72e` (which is based on `dev` @ `abb5288`)
- **Status:** implemented and validated locally; committed on the spike branch only.
  No push, deployment, preview trigger, or merge was performed.
- **Recommendation:** `test` (dev-preview look test), not promote yet.

## Objective

Replace the unlicensed procedural demo conifer painter from
`spike/conifer-billboards` with a permissively licensed, stylized Klamtii
fir/spruce card set, graded toward the product owner's Auto Modellista-like
direction (semi-realistic silhouette, cel-banded shading, saturated palette, not
photoreal and not faceted low-poly), and implement tiered all-billboard conifer
rendering:

- near/mid: two crossed alpha-cutout cards per tree (4 tris), using two
  distinct green variants where possible;
- far: one camera-facing Y-billboard per tree (2 tris) selected by distance
  with hysteresis, no shadows;
- low quality reduces density, distance, and tier thresholds while remaining
  card-based (no 3D tree tier and no low-poly fallback);
- placement/counts/RNG parity with the prior conifer pass is preserved.

## Licensing, attribution, and provenance

Source: **Klamtii Tree Sprites** — https://klamtii.itch.io/tree-sprites
(purchased/downloaded sprite pack already present at
`/tmp/opencode/tree-research/klamtii_full/`).

The pack's custom permissive license (`LICENSE.txt`, copied verbatim from
`.license.txt`) allows copying, modifying, distributing, and deriving works,
including commercial use, without asking permission; credit is appreciated but
not required, with no warranty or liability. `README.txt` is the original
package readme. Attribution/provenance and treatment notes are also in
`crates/sim-render/assets/conifer_klamtii/ATTRIBUTION.md`.

Only conifer groups **A** (full fir) and **B** (slim spruce) are used. The
instruction diagram `tree_cross.png`, broadleaf/hardwood groups, birch, and
dead/winter groups are **not** used.

### Atlas cell mapping

Four 512x512 cells in the left 1024x1024 quadrant of the existing 2048x1024
atlas (2x2 grid; cell row 0 = tree base):

| Cell | Position | Source PNG | Treatment |
|---|---|---|---|
| 0 | left/top | `tree_a0001.png` | Graded green full fir |
| 1 | right/top | `tree_a0002.png` | Graded green full fir |
| 2 | left/bottom | `tree_b0001.png` | Graded green slim spruce |
| 3 | right/bottom | `tree_a0003.png` | Derived gold regrade |

Tree `i` keeps the existing base variant assignment `i % 4`, so ~25% of trees
are gold. Green trees use two distinct green cells for their two crossed cards
(`[v, (v+1)%3]`); gold trees repeat the single gold cell on both planes so the
~25% all-gold tree assignment is preserved.

### Baked asset and reproducibility

`crates/sim-render/assets/conifer_klamtii/` contains:

- `LICENSE.txt`, `README.txt`, `ATTRIBUTION.md`
- `source/tree_a0001.png`, `tree_a0002.png`, `tree_a0003.png`, `tree_b0001.png`
- `bake_klamtii.py` — Python standard-library-only baker (no new Cargo/npm
  dependencies)
- `conifer_atlas_left.rgba` — 1024x1024 RGBA (4,194,304 bytes), row 0 of each
  cell is the tree base; embedded with `include_bytes!` in `vegetation.rs`.

Re-running `python3 crates/sim-render/assets/conifer_klamtii/bake_klamtii.py`
reproduces the raw quadrant byte-for-byte (verified with `cmp`).
SHA-256 of `conifer_atlas_left.rgba`:
`2ace543bd69065c778c4b3f72cd518e439ddff7fa67799445dfa11a887b9e17c`.

## Stylization

The raw Klamtii renders are dark photoreal CGI (mean opaque RGB around
`[18,28,10]` for A). The baker converts them toward the cel-shaded target while
keeping the detailed Klamtii silhouette:

1. computes sRGB luminance, masks it to the alpha silhouette, and box-blurs it
   (radius 5) so shading bands follow bough masses rather than needle noise;
2. normalizes luminance per sprite (10th..92nd percentile of opaque texels) and
   quantizes it into three cel bands at 0.34 / 0.68;
3. maps foliage and trunk separately (source `r >= g * 0.98` is treated as
   wood) to three-tone palettes:
   - green: shadow `(22,76,54)`, mid `(44,132,74)`, sunlit `(142,198,92)`
   - wood: `(72,40,28)`, `(126,74,42)`, `(184,122,68)`
   - gold: `(112,76,22)`, `(204,148,36)`, `(250,214,92)`
   - gold wood: `(80,44,26)`, `(142,82,40)`, `(204,138,66)`
   with a small high-frequency detail modulation (`±12%`) from the source
   luminance;
4. tightens cutout alpha with a smoothstep between 0.10 and 0.72;
5. bleeds graded edge colour 24 px outward into transparent texels (and fills
   the remainder with the sprite mean colour) so the renderer's linear-light
   box mip chain cannot pull black into alpha-test edges. Transparent alias
   texels are non-black while their alpha stays 0.

The conifer path remains **unlit and cheap** (`alphaTest 0.2`, single
`textureSample`, no tint/rim/toon ramp): the cel banding is baked into the
texture. No dark alpha fringe is visible in the browser captures.

## Tiered all-billboard rendering

### Geometry and instancing

- **Near/mid:** 2 crossed planes per tree at 90 degrees (4 tris), using two
  distinct green variants on green trees. The 2-cross silhouette was judged
  sufficient in browser captures; no 3rd card was needed.
- **Far:** 1 camera-facing Y-billboard per tree (2 tris). The vertex shader
  reuses card 0 as a vertical billboard built from the camera position (world
  up, horizontal right perpendicular to the view), and collapses card 1 to a
  degenerate point. Still one instanced tree draw and one instanced bush draw.
- All billboards remain alpha-test cutout (`alphaTest 0.2`, no blending, no
  sorting). Mass foliage is not drawn in the shadow pass, so far cards cast no
  shadows.
- Tree placement, spacing, candidate selection, jitter, raycasts, layer tree
  counts, and RNG consumption are unchanged; `add_mass_tree` still consumes the
  exact old draw sequence and now emits 2 cards per tree (4 tris) instead of 3.
- No 3D tree tier and no low-poly fallback were added.

### Distance thresholds, hysteresis, and low-end quality

Brown/CPU per-tree far state is kept in the renderer and written into the
per-instance `tint_phase.b` channel (the texture palette channel is not used by
the unlit conifer path; `tint_phase.g` carries card index for conifer cards).
Cards are updated with 4-byte `queue.write_buffer` writes on flips, or one bulk
write of the active range when >64 trees flip (teleport).

| Quality | far enter | far exit (hysteresis) | max draw distance | layer density |
|---|---:|---:|---:|---:|
| High | 55 m | 45 m | 90 m | 100% |
| Medium | 42 m | 34 m | 72 m | 75% (`ceil(3/4)`) |
| Low | 28 m | 22 m | 55 m | 50% (`ceil(1/2)`) |

Hysteresis rule: a near tree turns far at `distance >= far_enter`; a far tree
only returns to crossed cards at `distance <= far_exit`. Low quality therefore
renders fewer instances (density + distance), uses fewer layers, and switches
to 2-triangle Y-billboards much earlier; it never falls back to faceted
geometry.

### Tint / WebGPU uniformity lessons preserved

- Per-instance branch values remain flat-interpolated (`kind` and `variant` in
  `MassOut`), and the conifer far flag/card index are read only in the vertex
  shader.
- The fragment shader still performs exactly one unconditional `textureSample`
  before any branch (`select` chooses conifer vs legacy UV), preserving Tint
  uniform-control-flow validity.

## Proposed changes

- `crates/sim-render/assets/conifer_klamtii/**` — new baked Klamtii assets,
  source PNGs, license/readme/attribution, reproducible stdlib bake script.
- `crates/sim-render/src/vegetation.rs`
  - replaced the procedural demo conifer painter/atlas generation with
    `include_bytes!` of the baked Klamtii quadrant;
  - added `ConiferQuality` (thresholds/distance/layer scaling) and pure
    `conifer_far_for_distance` hysteresis selector;
  - `add_mass_tree` emits 2 crossed cards with distinct green variants, card
    index in `tint_phase.g`, far flag in `tint_phase.b`, variant in `.w`;
  - updated/added atlas, cutout-alpha, style, variant, 2-cross, gold-rate,
    hysteresis, and placement-parity tests.
- `crates/sim-render/src/mass_foliage.wgsl`
  - conifer vertex path: far card 0 becomes camera-facing Y-billboard, card 1
    collapses; near/mid path unchanged crossed planes;
  - unchanged single-sample uniform fragment path.
- `crates/sim-render/src/renderer.rs`
  - `MassFoliageGpu` keeps a CPU copy of conifer instances, per-tree far flags,
    near/far counts, requested/effective layers, and quality;
  - `recompute_tree_counts` applies quality layer scaling for conifer instances
    (legacy A/B instances unchanged);
  - `update_tiers` applies hysteresis and writes flip flags; called from frame
    uniform update and immediately on mass/quality changes;
  - `set_conifer_quality` / quality getters; mass uniform max distance follows
    quality.
- `crates/sim-render/src/lib.rs`
  - `set_vegetation_tier` passes quality to the renderer;
  - `style_info` adds conifer quality/thresholds/effective layers/near/far
    trees/near/far cards/visible triangles while preserving all existing fields.
- `web/style-spike/index.html`, `web/style-spike/main.ts`
  - HUD shows near/far tree counts, cards, visible triangles, and far
    exit/enter thresholds; stats refresh with the FPS sample; description
    updated. Legacy/conifer tree-style toggle retained.
- `web/tests/style-spike.spec.ts`
  - updated for 2-card conifers and added metrics/quality assertions (near+far
    reconcile, visible triangle formula, low quality reduces active instances,
    layers, and far threshold).

No contract, canonical/mirror, renderer public API, CI, agent-config, or shared
build config changes. `contract_change: null`.

## Verification (focused)

Run in `/home/joe/code/lapster-spike-conifer-klamtii` on
`spike/conifer-cards-klamtii`:

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 102 passed, 0 failed (doc-tests 0) |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (exit 0; only the pre-existing workspace manifest warning `unused field rust-version`) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run test:viewer -- tests/style-spike.spec.ts` | **PASS** — 8 passed (runs the normal `build:viewer` first, including `wasm-opt`; no build skip) |
| `git diff --check` | **PASS** (run before commit) |

Build caveat: the normal `build:viewer` path succeeded (binaryen `wasm-opt`
downloaded into ignored `web/.cache/` and used); there is no wasm-opt skip
caveat this time. `sim_render_bg.wasm` is 7.7 MB after `wasm-opt`, reflecting
the 4 MB embedded raw atlas (see risks). `web/track-import/main.js` was touched
by the build and restored before commit.

## Browser validation

Static server at `http://127.0.0.1:8130`, Loop Spline Point Terrain fixture
(`fixtures/tracks/loop-spline-point-terrain/pack.sima`), URL:

```text
http://127.0.0.1:8130/web/style-spike/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&quality=high&treeMass=12&bushMass=0&grass=0&v=klamtii-final
```

Chromium 1259 (Playwright) headless, `--enable-unsafe-webgpu
--enable-features=Vulkan --use-angle=swiftshader --enable-unsafe-swiftshader`.

| Path | Backend | Page/shader errors | High quality metrics | Low quality metrics |
|---|---|---|---|---|
| WebGPU / Tint | `BrowserWebGpu` | **0** | 7,124 active cards across 12 layers; 294 near trees (588 cards) + 3,268 far trees (3,268 cards); 7,712 visible tris; 24 draw calls | 3,568 active cards across 6 effective layers; 34 near trees (68 cards) + 1,750 far trees; 3,636 visible tris; 24 draw calls |
| WebGL2 fallback | `Gl` | **0** | same counts: 294 near + 3,268 far = 7,124 cards / 7,712 visible tris / 24 draws | same counts: 34 near + 1,750 far = 3,568 cards / 3,636 visible tris / 24 draws |

Exact totals: scene has 285 static near trees, 310 bushes, 2,285 candidates;
uploaded conifer set = 37,922 instances (18,961 trees x 2 cards) vs legacy
broadleaf set = 275,522 instances. At `treeMass=12`, high active = 7,124
conifer cards; low active = 3,568 cards (density/layer and early-far
reductions ~50% fewer active cards and ~53% fewer visible triangles). Stats
reconcile: `nearTrees + farTrees = activeInstances / 2`,
`visibleTriangles = nearTrees * 4 + farTrees * 2`.

### Browser hysteresis check (WebGL2, `treeMass=4`, high)

Using real orbit-camera wheel zoom (so the style-spike orbit controller owns
the camera):

- start: eye `[130.15, 9.52, -56.53]`, **93 near / 1,098 far**
- zoomed far out: eye `[287.15, 49.65, -158.24]`, **0 near / 1,191 far**
- zoomed back to the start view: **63 near / 1,128 far** (total 1,191)

The return keeps 30 trees in the 45..55 m hysteresis band in the far tier, so
the far-tier state transition works both ways and has hysteresis.

### Screenshots (not committed, in `/tmp/opencode/`)

- WebGL2 high (visual look): `/tmp/opencode/conifer-klamtii-webgl2-high.png`
- WebGL2 low: `/tmp/opencode/conifer-klamtii-webgl2-low.png`
- WebGPU high: `/tmp/opencode/conifer-klamtii-webgpu-high.png` (HUD/metrics
  visible; the WebGPU canvas itself captures blank in this headless SwiftShader
  environment)
- WebGPU low: `/tmp/opencode/conifer-klamtii-webgpu-low.png`
- Earlier same-build frames: `/tmp/opencode/klamtii-webgl2-high.png`,
  `/tmp/opencode/klamtii-webgl2-high-low.png`

WebGPU screenshot caveat: the WebGPU path validated the Tint shader module and
mass-foliage pipeline and rendered with `backend=BrowserWebGpu` and zero
page/shader/console errors, but Playwright screenshots of the WebGPU canvas are
white in this headless SwiftShader setup. A minimal standalone WebGPU page that
only clears the canvas red also captured no canvas pixels (`0,0,0`), confirming
this is an environment canvas-capture limitation rather than this scene's
content. Visual style screenshots therefore use the WebGL2 fallback, which
compiles the same WGSL through naga/GL and exercises the same atlas, card
tiers, quality scaling, and HUD.

## Findings

- The baked three-tone Klamtii cards read as stylized semi-realistic
  fir/spruce: detailed Klamtii silhouettes remain, crushed black CGI shadows
  are lifted to deep teal/green and warm brown, and sunlit boughs are bright
  yellow-green. Gold trees are clearly amber/gold. The result is visibly
  cel/painterly rather than photoreal or faceted low-poly.
- Alpha cutout is clean in browser captures; no dark fringe is visible at
  normal range, and the transparent alias texels are colour-bled (tested).
- Two crossed planes at 90 degrees with distinct green variants give an
  adequate conifer volume; no 3rd plane was needed. Gold trees repeat the one
  derived gold cell, which keeps the existing ~25% gold tree rate.
- Far single Y-billboards are visibly camera-facing and blend with the
  crossed-card near/mid trees; the far tier reduces visible triangles from 4
  per tree to 2 per tree. No shadows are cast by mass cards.
- Low quality is measurably cheaper at the same `treeMass`: 3,568 vs 7,124
  active card instances and 3,636 vs 7,712 visible triangles, with density
  layers 6 vs 12, far threshold 28/22 m vs 55/45 m, and draw distance 55 m vs
  90 m. Draw-call count is unchanged (one tree + one bush instanced draw).
- Placement parity is structural: the old per-tree RNG sequence is still
  consumed, layer tree counts are unchanged (300 trees/layer; 18,961 conifer
  trees total), and the legacy broadleaf A/B still works in place (8/8 focused
  spec tests).
- Tint/WebGPU uniformity lessons held: zero Tint/WebGPU validation errors and
  zero browser errors on both WebGPU and WebGL2.

## Risks

- **Wasm/asset size:** embedding 4 MB raw RGBA raises the optimized
  `sim_render_bg.wasm` to 7.7 MB. Acceptable for a spike look test; promotion
  may want a compressed texture format or separate async asset fetch (would
  touch renderer/contract boundaries).
- **CPU/memory:** the renderer keeps a CPU copy of conifer instances (up to
  ~2.4 MB) plus per-tree far flags, and scans active trees each frame for
  hysteresis, writing 4-byte flags on flips. Measured frame times here are
  dominated by software SwiftShader, not a GPU measure; verify on real low-end
  hardware.
- **External/XR camera:** `update_tiers` uses `self.camera.eye`, not a
  per-external-view eye. If mass foliage is later used in the stereo XR path,
  tier selection should use each view's eye or be disabled there.
- **Gold repetition:** gold trees use the same gold cell on both crossed
  planes (only one gold cell fits the 3-green + 1-gold atlas budget). If the
  product owner wants two gold variants, the atlas/budget needs revisiting.
- **Look tuning:** the bright sunlit clumps read quite saturated/lime; the
  palette and 25% gold rate are product decisions.
- **Baked lighting:** card-relative baked lighting does not follow world sun;
  same class of tradeoff as prior unlit conifer cards.
- **Headless WebGPU screenshots:** visual WebGPU capture cannot be saved in
  this environment; a human dev-preview look check on a real GPU is still
  recommended.

## Recommendation

**`test`** — sign off and deploy `spike/conifer-cards-klamtii` to the dev
preview for a product-owner look test of the Auto Modellista-style Klamtii
cards, gold rate, and near/far tiering. Do not promote yet: confirm the look
and asset-size tradeoff, and decide whether to add Klamtii to
`THIRD_PARTY_NOTICES.md` (architect-owned; credit is appreciated but the
license does not require it).

## Open questions

1. Does the product owner accept this cel-shaded/semi-realistic Klamtii
   palette and the ~25% gold tree rate?
2. Is the 4 MB embedded raw atlas (~7.7 MB optimized wasm) acceptable, or
   should promotion move the atlas to a compressed/async texture asset?
3. Are the tier thresholds (high 45/55 m, medium 34/42 m, low 22/28 m) and low
   quality 50% layer density the right defaults for low-end devices?
4. Should gold trees get a second derived gold variant (would need an atlas
   layout/budget change)?
5. Add a Klamtii credit line to `THIRD_PARTY_NOTICES.md` (architect-owned)
   even though the license says credit is optional?
6. If/when mass foliage enters the XR/external path, should tier hysteresis
   follow each eye's camera rather than the main camera?

## Architect sign-off

Date: 2027-01-01. Reviewed `0ba2d58` against `spike/conifer-billboards` @
`306b72e`. Diff limited to `crates/sim-render/**`, the
`crates/sim-render/assets/conifer_klamtii/**` assets, `web/style-spike/**`,
`web/tests/style-spike.spec.ts`, and this report. No contract, CI, agent-config,
or shared build-config changes. The Klamtii license, readme, attribution notes,
source PNGs, and stdlib-only baker are present; `conifer_atlas_left.rgba` matches
the reported SHA-256 `2ace543bd69065c778c4b3f72cd518e439ddff7fa67799445dfa11a887b9e17c`.

Architect re-run in `/home/joe/code/lapster-spike-conifer-klamtii`:

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 102 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only the pre-existing `rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run test:viewer -- tests/style-spike.spec.ts` | **PASS** — 8 passed (normal `build:viewer` incl. `wasm-opt`) |
| `git diff --check` | **PASS** |
| Visual review of `conifer-klamtii-webgl2-high.png` / `-low.png` | **PASS** — stylized semi-realistic fir/spruce cards, visible gold accent, no dark alpha fringe at normal range |

The low-quality capture shows the expected reduction in card density and earlier
far-tier switching; the HUD/stat reconciliation and WebGPU/Tint + WebGL2
validation from the spike are accepted, with the headless WebGPU canvas capture
limitation treated as environment-only.

Decision: **`test`** — accepted for dev-preview look validation only; not
promoted or merged. No push or deployment was performed.

Promotion follow-ups (open questions retained):

- Product-owner look decision on the graded palette/saturation and ~25% gold
  rate; decide whether a second gold variant is worth an atlas change.
- Resolve the asset-size tradeoff before promotion: 4 MB embedded raw RGBA
  raises the optimized wasm to ~7.7 MB; consider a compressed/async asset or
  explicitly accept it.
- Confirm tier thresholds (high 45/55 m, medium 34/42 m, low 22/28 m) and
  low-quality density on real low-end hardware; current frame times are software
  SwiftShader.
- Clean up the remaining non-billboard visuals for production: near-field
  legacy broadleaf foliage meshes and track-ed/`prop_tree_*` conifer geometry
  still coexist in the style-spike captures.
- Add a Klamtii credit/source line to `THIRD_PARTY_NOTICES.md` on promotion
  (attribution is optional under the pack license, but record provenance).
- If mass foliage enters the stereo XR/external path, select tier hysteresis per
  eye camera rather than the main camera.

Dev-preview deployment of `spike/conifer-cards-klamtii` remains a separate
architect action on product-owner request.


## Round 2: softer Klamtii look, no growth/pop, and real Drive integration

Date: 2027-01-01. Committed locally on `spike/conifer-cards-klamtii` on top of
architect sign-off `08ca5ef`; no push, deployment, merge, or Vite restart was
performed (the product-owner Vite server on port 3001, PID 765649, was left
running and validated against).

### Objective

1. Tone down the Klamtii card look: product-owner feedback said the trees were
   "a bit blotchy and over saturated".
2. Fix the pop-in/growth: conifer cards previously scaled with near/distance/
   behind fades and card 0 re-oriented at the far-tier switch.
3. Wire the Klamtii conifer card trees into the real Drive game behind
   `?trees=conifer`, replacing the pack's `prop_tree_*` visuals while keeping
   legacy Drive behavior intact.

### A. Palette and banding (less saturated, less blotchy)

Changed `crates/sim-render/assets/conifer_klamtii/bake_klamtii.py`:

- **Palette:** replaced bright lime/yellow-green with natural deep forest/
  sage greens and a softer amber/olive gold:
  - green: `(30,62,50)` shadow, `(56,106,70)` mid, `(122,153,96)` sunlit
  - green wood: `(76,50,38)`, `(128,88,60)`, `(178,132,94)`
  - gold: `(86,72,36)`, `(156,130,56)`, `(206,178,98)`
  - gold wood: `(84,56,36)`, `(136,98,56)`, `(188,148,94)`
- **Softer banding:** replaced hard 3-band quantization with smoothstep
  transitions between the three tones (ramps `(0.26,0.50)` and `(0.60,0.84)`),
  raised the masked luminance blur radius from 5 to 8, and lowered the
  high-frequency detail modulation from `±12%` to `±6%`.
- Kept the 2x2 512x512 atlas layout, source cell mapping (A1, A2, B1 green;
  A3-derived gold), ~25% gold tree assignment, tightened cutout alpha
  (`smoothstep 0.10..0.72`), 24 px edge colour bleed, and stdlib-only baker.
- Regenerated `conifer_atlas_left.rgba` (4,194,304 bytes); new SHA-256:
  `9d67b8eff44474858c19032018b8c06a4e91ce135f54a3d3038f6464784582c3`
  (supersedes round-1 `2ace543b...`). Re-running the baker reproduces it
  byte-for-byte. Updated `ATTRIBUTION.md` treatment notes; license/readme and
  provenance unchanged.

In-engine the trees read as stylized semi-realistic fir/spruce with softer
painted clusters, no bright lime masses, and a gentler amber/olive gold; still
not photoreal and not low-poly. The existing green/gold atlas unit tests pass
unchanged with the new palettes.

### B. Pop-in / growth fix

Changed `crates/sim-render/src/mass_foliage.wgsl` and the mass uniform:

- **Conifer geometry size is now constant at all distances.** The conifer path
  no longer multiplies `local` by the near/behind/distance fade (legacy/bush
  cards still use the old geometry fade unchanged). Instead conifers compute a
  continuous visibility (`fade`, including the card-1 far dissolve) and pass it
  as a flat varying to the fragment shader.
- **Ordered screen-space dither discard instead of scaling:** conifers keep
  `alphaTest 0.2` and additionally discard with IGN dithering
  (`ign_dither(clip_position.xy)`) when `conifer_visibility <= dither`. This
  applies to near fade (1..3.5 m), distance fade (82..100% max distance), and
  behind-camera fade as an alpha-test/dither dissolve, with no blending,
  sorting, or geometry growth.
- **No far-tier orientation pop:** card 0 is a camera-facing Y-billboard at all
  distances (not only far); card 1 stays the fixed crossed plane. At the far
  switch only card 1 changes.
- **Card 1 dissolves across the hysteresis band:** `MassUniform` now carries
  `tier_params` (far enter/exit). Card 1 visibility is
  `clamp((far_enter - distance) / (far_enter - far_exit), 0, 1)` — 1 at/below
  `far_exit`, 0 at/above `far_enter`. The far-tier hysteresis flag still flips
  at 55/45 m (high; 42/34 medium; 28/22 low); card 1 collapses only once the
  flag is far and `distance >= far_enter`, after its dissolve is complete, and
  uncollapses on the return pass while the flag is still far so it dithers back
  in smoothly. Hysteresis, instancing, alpha-test, light quality/density
  scaling, and no far shadows are preserved.
- Added `conifer_card1_visibility` test helper and unit test
  `conifer_card1_dissolves_across_the_hysteresis_band` covering endpoints,
  midpoint, ordering, and all three quality thresholds.
- WebGPU/Tint uniformity preserved: the single unconditional `textureSample`
  remains before any branch; the new per-card visibility is flat-interpolated;
  the new dither uses the fragment position only after sampling.

Browser zoom around the thresholds now shows no card scaling; near/mid trees
retain full card size, far trees are single camera-facing billboards, and the
near/far counts still obey hysteresis (style-spike high, WebGL2: default
294 near / 3,268 far; zoomed out 184 near / 3,378 far; returned 231 near /
3,331 far — the hysteresis band keeps 63 trees far on return).

### C. Real Drive integration (`?trees=conifer`)

- **Scene build:** added `Scene::build_drive_conifer` and
  `Scene::build_garage_conifer`, used by `DrivePackData::build_scene` when
  conifer mode is requested. In this mode:
  - the Klamtii mass vegetation is built through the existing
    `vegetation::build` path and attached (`scene.mass_foliage` + atlas
    texture); the old static near/mid/far legacy broadleaf meshes are **not**
    added to the scene;
  - track-pack meshes whose names start with `prop_tree_` (or `tree_cards`) are
    omitted during scene build; non-tree props (`prop_block`, `prop_tire_*`)
    and collision (`col_prop`) are left untouched;
  - `TrackVisual`/collision are unchanged; new mass trees are visual-only and
    old tree-trunk collision remains (documented follow-up).
- **Wasm API:** added `DriveViewer::create_with_trees(..., tree_mode)` (keeps
  existing `DriveViewer::create`/`create_dual`/`create_external` signatures and
  behavior). `"conifer"` enables conifer mode; defaults are High quality and
  12 tree-mass layers. Added `DriveViewer` methods `set_tree_mass`,
  `set_tree_style`, `set_vegetation_tier`, and `tree_info()` (mode, quality,
  thresholds, omitted prop-tree count, legacy static mesh count, mass
  instances/near/far/visible triangles). Added `RendererSet` fan-out/query
  wrappers so tier/mass updates reach the Drive render loop (`update()` already
  renders mass foliage and calls the frame uniform/tier update each frame).
  Added `treeMode`/`massFoliage` fields to the Drive scene debug info.
- **Drive page:** `web/drive/main.ts` reads `trees=conifer` and calls
  `DriveViewer.create_with_trees(..., "conifer")`; otherwise it keeps the old
  `DriveViewer.create` path and `trees=high|low|cards` `set_tree_detail`
  behavior. Optional conifer query overrides: `treeMass=<layers>` and
  `treeQuality=low|medium|high` (or `quality=`). Default car loading works with
  the requested URL (loop-spline + mazda-rx7); no extra car param needed.
- **Tests:** added `garage::tests::build_garage_conifer_omits_prop_trees_and_attaches_mass_foliage`
  (omits `prop_tree_*`, keeps `prop_block`, attaches mass foliage, no static
  style meshes, valid texture index) and focused Playwright
  `web/tests/drive-conifer.spec.ts` (conifer mode on Loop Spline, prop-tree
  omission, prop_block/prop_tire retained, default 12 layers/counts reconcile,
  low tier reduces instances and stays card-based; legacy mode keeps prop trees
  and `trees=cards` detail semantics).

### Verification (Round 2, focused)

Run in `/home/joe/code/lapster-spike-conifer-klamtii`:

| Command | Result |
|---|---|
| `python3 crates/sim-render/assets/conifer_klamtii/bake_klamtii.py` | **PASS** — re-ran twice; asset SHA-256 reproducible (`9d67b8ef...`) |
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 104 passed, 0 failed (new card-1 dissolve + Drive conifer scene tests) |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.package.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** (via `test:viewer`; normal wasm-opt build, `web/track-import/main.js` restored before commit) |
| `npm --prefix web run test:viewer -- tests/style-spike.spec.ts tests/drive-conifer.spec.ts` | **PASS** — 10 passed (8 style-spike + 2 new Drive conifer specs) |
| Real Drive URL on Vite `127.0.0.1:3001` (WebGPU/Tint + WebGL2) | **PASS** — ready, 0 page/shader/console errors |
| `git diff --check` | **PASS** (run before commit) |

Browser validation of the real Drive URL (Vite on port 3001, product-owner URL):

```text
http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer
```

- **WebGL2 (`Gl`) and WebGPU/Tint (`BrowserWebGpu`):** both load the Loop
  Spline track with default car `mazda-rx7` ("loop-spline-point-terrain +
  mazda-rx7 · Red"), status `ready`, zero page/shader/console errors; Vite PID
  765649 left running.
- **Omitted pack trees:** `prop_tree_*` mesh count in scene = 0 (5 omitted);
  `prop_block`, `prop_tire_white`, `prop_tire_blue` present; no
  `style-foliage-*`/`style-trunks-*` legacy broadleaf meshes;
  `treeMode = "conifer"`; `legacyStaticTreeMeshes = 0`.
- **Metrics (identical on both backends):** uploaded conifer set 37,922
  instances (18,961 trees x 2 cards), legacy set 275,522; active at default
  12 layers = 7,124 cards; 344 near trees (688 cards) + 3,218 far trees
  (3,218 cards) = 7,812 visible triangles; scene stats drawCalls 109
  (track + car; one instanced tree draw added at render). Low tier via
  `set_vegetation_tier("low")` (or `?treeQuality=low`): 3,568 active cards,
  6 effective layers, 47 near trees + 1,737 far trees, 3,662 visible triangles,
  thresholds 22/28 m vs 45/55 m — still card-only.
- **Drive loop:** physics tick advances, car/gear updates and the page accepts
  input after load; no runtime errors while the quality tier changed in place.
- **Screenshots (not committed, `/tmp/opencode/`):**
  - `/tmp/opencode/r2-drive-conifer-webgl2.png` (real Drive default URL, high)
  - `/tmp/opencode/r2-drive-conifer-webgl2-driving.png`
  - `/tmp/opencode/r2-drive-conifer-webgl2-low.png`
  - `/tmp/opencode/r2-drive-conifer-webgpu.png` (HUD/canvas capture limitation
    applies as in round 1; WebGPU metrics validated via backend and parity)
  - `/tmp/opencode/r2-style-spike-webgl2-high.png`,
    `-zoom-band.png`, `-low.png`; WebGPU style-spike metrics parity confirmed.
- **Style-spike:** 7,124 active cards / 7,712 visible tris / 24 draw calls at
  high; low 3,568 cards / 3,636 tris; legacy toggle still works (8/8 tests).
- **WebGPU screenshot caveat:** as in round 1, headless SwiftShader WebGPU
  canvas screenshots capture blank; the same minimal-clear test confirms the
  environment limitation. WebGPU pipeline/Tint validation, backend identity,
  and metrics matched WebGL2 with zero errors.

### Findings (Round 2)

- The new palette/banding is visibly calmer: no lime/yellow-green highlights;
  greens are deep/sage and gold is softer amber/olive; the source Klamtii
  silhouette and trunk detail remain readable. The product owner should judge
  whether the palette is now too muted or about right.
- Conifer cards no longer grow or shrink with distance/near/behind fades; only
  fragment dithering changes. The far switch no longer reorients card 0 and
  card 1 dissolves across the hysteresis band before collapse, removing the
  large pop/growth at the threshold. Very close trees (<3.5 m) now show IGN
  stipple instead of shrinking; this is visible only when the camera is almost
  inside a card (some style-spike foreground captions show it).
- The real Drive page now renders Klamtii card conifers on Loop Spline out of
  the box with default `mazda-rx7`, hides all five `prop_tree_*` props, keeps
  `prop_block`/`prop_tire_*`, and has no static legacy broadleaf meshes. Both
  WebGPU/Tint and WebGL2 paths are clean.
- Legacy Drive behavior is intact: default mode still shows pack prop trees and
  supports `trees=high|low|cards` detail.
- Existing `col_prop` collision remains, so old tree-trunk collision volumes
  still block/settle the car even though their visuals are gone; new mass trees
  are visual-only. Track-ed/exported card conifer collision and prop cleanup
  remain follow-up work.

### Risks (Round 2)

- **Collision mismatch:** old `col_prop` tree collision remains; new mass trees
  do not collide. Cars may hit invisible old trunks and drive through new
  visual trees.
- **Visual-only trees:** mass trees are generated from grass/verge candidates
  independent of track-ed prop placement; density/placement differs from the
  pack's authored trees.
- **XR/dual external path:** `create_dual`/`prepare_xr`/`create_external` build
  scenes with `conifer_trees = false`; only the flat `create_with_trees` path
  enables conifer mode. Entering VR from a `?trees=conifer` page would attach a
  legacy external scene. Documented follow-up rather than a flat Drive blocker.
- **Query surface:** `?trees=conifer` is a spike query flag on Drive; default
  Drive remains legacy until the product owner decides to switch.
- **Asset size unchanged:** still 4 MB raw atlas (~7.7 MB optimized wasm);
  promotion decision still pending.
- **Dithering at very close range:** ordered/IGN dither is visible as stipple
  when the near fade is active (<3.5 m) or during the 45..55 m card-1 dissolve;
  no geometry scaling or blending is used.
- **Headless WebGPU screenshots:** still blank in this environment; real-GPU
  visual check recommended.

### Recommendation (Round 2)

**`test`** — keep this on `spike/conifer-cards-klamtii` for a product-owner look
test in the real Drive page (`?trees=conifer` on Loop Spline) and style-spike.
After sign-off, the architect may share/push the spike branch for dev-preview
validation. Do not promote yet: confirm the calmer palette and gold rate, decide
the collision/prop cleanup follow-up, decide whether conifer mode should become
the default Drive trees, and settle the XR/external tree mode and asset-size
questions.

### Open questions (Round 2)

1. Is the calmer sage/amber palette now right, or does it need a small warmth/
   contrast bump?
2. Is the near-fade IGN stipple at very close range acceptable, or should the
   conifer near fade be shortened/hard-cut?
3. Should old `col_prop` tree collision be removed/replaced in conifer mode, and
   should track-ed card-prop collision become a follow-up?
4. Should `?trees=conifer` eventually become the Drive default (and should the
   pack `prop_tree_*` meshes be omitted permanently)?
5. Are query overrides `treeMass` and `treeQuality`/`quality` the right
   names/controls, or should Drive UI expose tree quality/mass?
6. Support conifer trees in the XR/external/dual Drive path (prepare_xr) or
   keep conifer flat-only for now?
7. Add Klamtii credit/provenance to `THIRD_PARTY_NOTICES.md` (architect-owned)
   before promotion?

## Architect sign-off (Round 2)

Date: 2027-01-01. Reviewed `9ba1317` against round-1 sign-off `08ca5ef`. Diff
limited to `crates/sim-render/**` (vegetation, mass shader, renderer, scene,
garage, presentation, lib), the `crates/sim-render/assets/conifer_klamtii/**`
bake/source/attribution files, `web/drive/main.ts`,
`web/tests/drive-conifer.spec.ts`, and this report. No contract, canonical/mirror,
CI, agent-config, or shared build-config changes. No push, deployment, merge, or
Vite restart; the product-owner server on port 3001 (PID 765649) was left running.

Architect re-run in `/home/joe/code/lapster-spike-conifer-klamtii`:

| Command | Result |
|---|---|
| `sha256sum crates/sim-render/assets/conifer_klamtii/conifer_atlas_left.rgba` | **MATCHES** `9d67b8eff44474858c19032018b8c06a4e91ce135f54a3d3038f6464784582c3` |
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 104 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run test:viewer -- tests/style-spike.spec.ts tests/drive-conifer.spec.ts` | **PASS** — 10 passed (8 style-spike + 2 Drive conifer), normal `build:viewer` incl. `wasm-opt` |
| `git diff --check` | **PASS** |
| LAN Vite 3001 + drive URL HTTP checks | **PASS** — 200, rebuilt wasm served |
| Visual review of `r2-drive-conifer-webgl2.png` and `r2-style-spike-webgl2-high.png` | **PASS** — calmer sage/deep-green + softer amber gold, real Drive conifers replacing prop trees, no dark alpha fringe |

Decision: **`test`** — accepted for product-owner LAN testing in the real Drive
page via `?trees=conifer`; not promoted or merged. The real Drive URL is
`http://192.168.1.32:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer`,
with optional `treeMass=<layers>` and `treeQuality=low|medium|high` overrides;
omitting `?trees=conifer` keeps the existing legacy Drive tree behavior.

Product-owner feedback addressed: less blotchy/over-saturated bake (softer
smoothstep bands, blur radius 8, reduced detail modulation, sage/amber/olive
palette); constant conifer card size with IGN dither fades, camera-facing card 0
at all distances and card-1 dissolve across the hysteresis band (no geometry
growth/orientation pop); actual Drive integration hides `prop_tree_*` visuals and
attaches the Klamtii mass vegetation.

Promotion follow-ups (open questions retained):

- Collision mismatch: old `col_prop` tree-trunk collision remains while the new
  mass trees are visual-only; decide whether to clear/replace tree collision and
  how track-ed exports card-prop collision.
- Mass tree placement comes from grass/verge candidates, not authored track-ed
  prop positions; decide whether that is acceptable or track-ed should author
  card-prop runs.
- `?trees=conifer` is a spike query flag; decide whether it should become the
  Drive default and whether `prop_tree_*` visuals are omitted permanently.
- Near-fade IGN stipple is visible at very close range (<3.5 m); decide whether
  to shorten/hard-cut the near fade.
- XR/dual/external Drive paths remain legacy (`conifer_trees=false`); decide
  whether conifer mode must support them and use per-eye tier hysteresis.
- 4 MB raw atlas keeps optimized wasm around 7.7 MB; decide compressed/async
  asset before promotion.
- Add Klamtii credit/provenance to architect-owned `THIRD_PARTY_NOTICES.md`
  before promotion (license does not require attribution).
- Confirm palette warmth/contrast and tree mass/quality defaults on real
  low-end hardware.


## Round 3: single-billboard trees, unique spacing, gentler wind, smoother bake

Date: 2027-01-01. Fast follow-up on `spike/conifer-cards-klamtii` for direct
product-owner testing in the real Drive page; no Playwright/browser automation,
full gate, push, deployment, merge, or Vite restart was performed. Vite PID
765649 on port 3001 was left running; rebuilt `web/pkg` is served by it and the
Drive conifer URL returned HTTP 200.

### What changed

**A. One card per tree (no crossed planes, no far/near split):**

- `add_mass_tree` now emits one camera-facing Y-billboard per tree (2 tris)
  instead of two crossed cards. Variant is still `tree i % 4` (~25% gold).
- Removed card-1 dissolve/collapse, far-tier hysteresis, CPU far flags,
  `tier_params`, and the near/far metrics. `ConiferQuality` now only scales
  layer density (`scale_layers`) and max draw distance (`55/72/90 m` for
  low/medium/high); trees remain single alpha-test cards at all distances.
  Removed the conifer instance CPU copy and per-frame tier scan.
- Updated `style_info`, Drive `tree_info`, style-spike HUD (`tree cards`:
  `N trees ×1 card · 2N tris · max distance`), and focused style-spike /
  Drive conifer Playwright assertions to the single-card metrics.
- Rationale: every card carried the baked trunk, so crossing two variants
  showed two trunks and intersecting planes; one billboard removes double
  trunks and self-conflict entirely.

**B. Unique, spaced placement:**

- `build_mass` no longer samples tree candidates with replacement. It keeps a
  pool of unused candidate indices (`swap_remove` with RNG) across and within
  layers, jitters each candidate, and enforces horizontal spacing
  `MASS_TREE_SPACING_SQ = 4.6² m²` against all previously placed mass trees.
- Candidates are discarded when rejected by raycast/surface/road/spacing and
  are never reused. When the unique candidate pool is exhausted, tree layers
  stop being appended, so `tree_layer_ends` length / `maxLayers` reflects the
  number of usable layers honestly; `set_tree_mass` still clamps requested
  layers and the slider/API keep working. Bushes keep their existing sampling
  (not in tree feedback scope). Legacy A/B uses the same accepted tree points
  and still emits trunk + broadleaf cards at those points.
- On the 16-candidate flat unit fixture, placement now yields exactly 16
  unique spaced trees in 1 layer (previously 16 layers × 300 sampled trees with
  duplicates); pairwise spacing is asserted in the unit test.

**C. Gentle planted sway:**

- `CONIFER_WIND_SPEED` reduced from `0.4` to `0.16`; conifer sway amplitude
  reduced to `0.10 × cardHeight` and weighted by `(uv.y)²` (zero at the trunk
  base, `uv.y = 0`), with the tree yaw still used as the sway frame. Top sway is
  roughly ~29% of the previous displacement and the base no longer moves.
- Legacy/bush wind weight also changed from `0.5 + 0.5·uv.y` to `uv.y²` so
  bases stay planted; their amplitude/formula is otherwise unchanged.

**D. Smoother look and no near stipple:**

- `bake_klamtii.py` now maps blurred luminance (radius 10) along a continuous
  four-stop palette gradient using smoothstep segments over wide luminance
  ramps (`TONE_STOPS = 0, 0.34, 0.67, 1.0`), removing hard/flat cel plateaus and
  patchy clumps. Palettes are natural deep/sage greens with warm wood and soft
  amber/olive gold (not grey; still subtle detail modulation `±6%`). Alpha
  cutout tightening and 24 px colour bleed unchanged; same 2x2 cell mapping,
  4 variants, ~25% gold.
- New atlas SHA-256: `4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`
  (supersedes round-2 `9d67b8ef...`); baker reproduced it byte-for-byte. Updated
  `ATTRIBUTION.md` stylization notes.
- Removed IGN near-fade dither/stipple entirely: conifers no longer scale or
  dither on near/behind/distance fades. Near/behind rely on normal depth/clip;
  far uses a clean hard discard at `max_distance` (no blending/sorting, single
  unconditional texture sample and alpha-test 0.2 retained).

### Quick verification (Round 3)

| Command | Result |
|---|---|
| `python3 crates/sim-render/assets/conifer_klamtii/bake_klamtii.py` | **PASS** — reproducible SHA-256 `4770a279...` |
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 103 passed, 0 failed (single-card, **quarter-gold**, unique-placement spacing, Drive conifer scene tests) |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** — regenerated `web/pkg` and page bundles; `web/track-import/main.js` restored before commit |
| `curl -s -o /dev/null -w '%{http_code}' 'http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer'` | **200** |
| `git diff --check` | **PASS** |

Per the round-3 timing constraint, no Playwright/browser-automation run was
executed. Metrics semantics after the change:

- conifer `instances` = deduped unique spaced trees (one card each, no longer
  2×); `activeInstances` = active cards = active trees;
- `activeTrees == activeInstances`; `visibleTriangles = activeInstances × 2`;
- `maxLayers` = number of usable unique tree layers (Loop Spline has 2,285
  candidates before spacing, so at most 8 layers of 300; default Drive request
  of 12 clamps to the available layers and `requestedLayers` reports the clamp);
- low quality halves/quarters layers and lowers max distance to 55 m, still
  card-based.

### Risks (Round 3)

- **Fewer trees:** unique spacing reduces total mass trees/layers versus the
  previous replacement sampling (density is now bounded by the unique candidate
  pool and spacing); product owner may want a denser candidate grid or smaller
  spacing if the forest feels thinner.
- **Single billboard:** one camera-facing card per tree avoids double trunks and
  self-conflict but has less side-volume than two crossed cards when orbiting a
  nearby tree.
- **Far hard cutoff:** trees now disappear cleanly at max distance (90 m high,
  72 m medium, 55 m low) with no dither; this can be visible at the far edge.
- **Old collision:** `col_prop` tree collision still remains while new mass
  trees are visual-only.
- **Drive/XR:** `?trees=conifer` remains flat-path only; dual/XR/external paths
  still build legacy trees.
- **Asset/wasm size:** unchanged 4 MB raw atlas (~7.7 MB optimized wasm).

### Recommendation (Round 3)

**`test`** — keep on `spike/conifer-cards-klamtii` for immediate product-owner
look validation in the live Drive `?trees=conifer` page (Vite 3001). After
look/density feedback, decide spacing/candidate density, whether single-card
trees are sufficient, far cutoff fade, and collision/XR follow-ups before
promotion.

### Open questions (Round 3)

1. Is single-billboard enough visually, and is the new tree density/spacing
   right (too sparse/too dense)?
2. Is the hard cutoff at max distance acceptable, or is a very short far-edge
   dither preferred?
3. Is the calmer four-stop palette right, or should it get a little more
   contrast/warmth?
4. Should `MASS_TREE_SPACING_SQ` stay 4.6 m or be tuned lower/higher on Loop
   Spline?
5. Collision (`col_prop`) and XR/conifer-mode follow-ups remain as in round 2.

## Architect sign-off (Round 3)

Date: 2027-01-01. Reviewed `f6ebf3b` against `4db9670`. Diff limited to the
Klamtii bake/atlas, `crates/sim-render/**`, `web/style-spike/**`,
`web/tests/{style-spike,drive-conifer}.spec.ts`, and this report. No contract,
canonical/mirror, CI, agent-config, or shared build-config changes. Vite on 3001
(PID 765649) left running; Drive conifer URL returns HTTP 200; atlas SHA-256
matches `4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`.

Addressed product-owner feedback: single camera-facing card per tree (no double
trunk/self-intersection), unique mass-tree candidates with 4.6 m spacing (no
duplicate/overlapping spawns), planted gentle canopy-only wind (uv.y², speed
0.16), smoother four-stop sage/amber bake with no near stipple, and clean
alpha-test cutout without geometry scaling.

Decision: **`test`** — accepted for product-owner testing in the live Drive
`?trees=conifer` page. Per the product-owner's fast-spike request, the architect
ran only quick status/hash/URL/listener checks here; the spike reports quick
bake/cargo/build checks and unit tests passing. Focused Playwright specs were
updated but intentionally not re-run in this fast round. No push/deploy/merge.

Round-3 follow-ups: confirm the thinner unique-placement density and spacing on
Loop Spline (2,285 candidates => ~8 usable layers), whether single-card volume is
sufficient up close, the clean far hard cutoff, palette contrast, and retained
round-2 follow-ups (collision, XR, asset size, THIRD_PARTY_NOTICES).


## Round 4: farther far-only fade and sunken root flare

Date: 2027-01-01. Fast follow-up on `spike/conifer-cards-klamtii` for live
product-owner testing in Drive; no Playwright/browser automation, long suites,
push, deploy, merge, or Vite restart. Vite PID 765649 on port 3001 was left
running; rebuilt `web/pkg` is served there and the Drive conifer URL returned
HTTP 200.

### What changed

**Far-only fade restored, much farther and wider:**

- Round 3's clean hard cutoff at 55/72/90 m was replaced with a long far-only
  fade using IGN screen-space dither discard (alpha-test, no blending/sorting,
  single unconditional texture sample).
- `ConiferQuality::max_distance` increased to **175 m High / 135 m Medium /
  98 m Low** (was 90/72/55 m).
- Conifer visibility stays `1.0` until the last 38% of max distance
  (`smoothstep(max_distance * 0.62, max_distance, distance)`), then fades to 0
  at max distance. At High: fade starts at 108.5 m, band 66.5 m; Medium:
  83.7..135 m; Low: 60.76..98 m.
- No near fade or near dither: normal-distance trees have visibility 1.0, so
  the IGN check never discards them and there is no foreground stipple. Card
  geometry size is constant (no scale growth), no far-tier collapse, and one
  camera-facing billboard per tree remains.
- `maxDistance` in style-spike/Drive HUD/tree metrics automatically reflects
  the new values; no metric schema change was required.

**Root flare sunk into terrain:**

- Added `CONIFER_ROOT_SINK_FRACTION = 0.09` in `vegetation.rs`. Mass conifer
  card centers are lowered by 9% of the per-tree card height, so the card
  bottom sits `0.09 × cardHeight` below the terrain hit (`0.765 m` at the full
  8.5 m card, roughly `0.38..0.92 m` across the 0.5..1.2 scale range). The
  terrain depth test hides most of the baked Klamtii root flare while the trunk
  still meets the ground without floating or excessive burying.
- Unique spaced placement, single camera-facing card, `uv.y²` planted wind
  weight, `CONIFER_WIND_SPEED = 0.16`, and the four-stop bake from round 3 are
  unchanged. Bake script/atlas were not touched (SHA-256 remains
  `4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`).
- Updated unit tests: card-ground test now asserts the root sink offset
  (`conifer_card_is_sunk_to_hide_the_root_flare`), and quality-distance test
  pins the new 98/135/175 m thresholds. Style-spike/Drive specs already assert
  relative max-distance ordering and field presence, unchanged.

### Quick verification (Round 4)

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 103 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** — rebuilt `web/pkg`; `web/track-import/main.js` restored before commit |
| `curl` on `http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer` | **200** |
| `git diff --check` | **PASS** |

No bake run was needed because the atlas/baker were untouched. Per constraint,
no Playwright/browser automation was run; visual confirmation remains the live
product-owner test on Vite 3001.

### Metrics / expected behaviour

- Single camera-facing card per tree (2 tris); unique spaced tree pool and
  usable layers unchanged from round 3 (`activeInstances == activeTrees`,
  `visibleTriangles = activeInstances × 2`).
- High max distance 175 m with fade band 108.5..175 m; Medium 135 m with
  83.7..135 m; Low 98 m with 60.8..98 m. No pop at the old 90/72/55 m edge;
  fade occurs while trees are tiny and only at the far boundary.
- Root sink: 0.765 m at full card height (9%); card bottom extends below
  terrain, terrain depth hides the root flare.

### Risks (Round 4)

- **More far cards / fill cost:** raising the cull distance to 175/135/98 m
  keeps more 2-tri cards in the far fade band; visible triangles increase
  versus round 3's 90 m cutoff (still capped by the unique tree pool and low
  quality still scales layers/distance).
- **Far dither visibility:** IGN discard at the far edge may be faintly
  visible as the trees fade; no near stipple.
- **Root sink tuning:** 9% may be slightly too much/little on steep terrain or
  very small scale cards; depth clipping under terrain can hide the lowest
  trunk but should not float.
- **Existing risks retained:** unique-spacing density, old `col_prop` collision
  vs visual-only trees, XR/legacy external path, ~7.7 MB wasm/4 MB asset.

### Recommendation (Round 4)

**`test`** — keep on `spike/conifer-cards-klamtii` for immediate product-owner
validation on the live Drive page (Vite 3001). Tune fade distance/root sink
only if the product-owner test finds a visible edge or too much/little trunk.

### Open questions (Round 4)

1. Is the 108.5..175 m High far fade now pop-free in motion, and is the far
   dither subtle enough?
2. Is 9% root sink the right amount on Loop Spline, or should it be 8% / 10%?
3. Are the farther High/Medium/Low distances acceptable for low-end frame rate
   on real hardware?
4. Round 3 open questions on density/spacing, single-billboard look, collision,
   and XR remain.

## Architect sign-off (Round 4)

Date: 2027-01-01. Reviewed `f9b1b1a` against `191bb87`. Diff limited to
`crates/sim-render/src/{mass_foliage.wgsl,vegetation.rs}` and this report. No
contract, canonical/mirror, CI, agent-config, or build-config changes. Vite on
3001 (PID 765649) left running; Drive conifer URL returns HTTP 200.

Addressed round-3 feedback: far hard cutoff replaced with quality max distances
98/135/175 m (low/medium/high) and a far-only smoothstep fade over the last 38%
(start 60.8/83.7/108.5 m) applied as alpha-test IGN dither discard (no near
stipple, no geometry scaling, no blending). Conifer card centers lowered by
`CONIFER_ROOT_SINK_FRACTION = 0.09` of card height (0.765 m at 8.5 m) so the root
flare sits below terrain. Atlas unchanged (SHA-256 `4770a279...`), unique
spacing/single camera-facing card/planted wind unchanged.

Decision: **`test`** — accepted for product-owner reload/test on the live Drive
`?trees=conifer` page. Per the fast-spike rule, only quick status/listener/URL
checks were run here; the spike reports quick fmt/unit/clippy/wasm/build checks
passing and no Playwright run. No push/deploy/merge.

Round-4 follow-ups: confirm the 108.5..175 m far fade is pop-free in motion and
far dither subtle, confirm 9% root sink on slopes/small trees, and check farther
draw-distance fill cost on low-end hardware; round-3 open questions on density,
collision, XR, and asset size remain.


## Round 5: restore near fade stipple (conifers only)

Date: 2027-01-01. Fast follow-up on `spike/conifer-cards-klamtii` for the
product owner; no Playwright/browser automation, long suites, push, deploy,
merge, or Vite restart. Vite PID 765649 on port 3001 was left running; rebuilt
`web/pkg` returned HTTP 200 on the Drive conifer URL.

### What changed

- In `crates/sim-render/src/mass_foliage.wgsl`, the conifer path now multiplies
  the existing far visibility by the round-2 near fade
  `near_fade = smoothstep(1.0, 3.5, distance_xz)`:
  `conifer_visibility = near_fade * far_fade`. Both near (1..3.5 m) and far
  (last 38% of max distance, starting at 108.5 m high) fade use the existing
  IGN screen-space dither discard in the alpha-test fragment path.
- Visibility remains 1.0 at normal distances (near_fade = 1 beyond 3.5 m and
  far_fade = 1 before 62% max distance), so no stipple appears on normal-range
  trees, no geometry scaling, no blending/sorting, and normal clip/depth still
  handles behind-camera cards.
- All round-3/4 behavior retained: single camera-facing billboard per tree,
  unique spaced placement, planted `uv.y²` gentle wind (`CONIFER_WIND_SPEED =
  0.16`), 9% root sink, four-stop smoother bake, far distances 98/135/175 m.
  Legacy/bush behavior unchanged; single unconditional textureSample before
  branches and flat `conifer_visibility` keep WebGPU/Tint uniformity valid.
- No Rust visibility helper exists to update; shader-only change, unit tests
  unchanged.

### Quick verification (Round 5)

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 103 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** — rebuilt `web/pkg`; `web/track-import/main.js` restored before commit |
| `curl` on `http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer` | **200** |
| `git diff --check` | **PASS** |

No bake run was needed; atlas SHA-256 unchanged
(`4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`). No
Playwright/browser automation was run per constraint; product owner tests the
live Vite page.

### Risks (Round 5)

- Near fade dither is intentionally visible as IGN stipple inside 1..3.5 m of
  the camera (the requested behavior); it does not appear at normal range.
- Far fade/dither and round-4 distance/fill-cost, root-sink tuning, collision
  and XR risks remain unchanged.

### Recommendation / open questions (Round 5)

**`test`** — live product-owner validation on Drive `?trees=conifer` (Vite
3001). Open question: is the 1..3.5 m near fade stipple the desired look/range,
or should the near window be tuned (e.g. shorter/longer)?

## Architect sign-off (Round 5)

Date: 2027-01-01. Reviewed `fe5edf1` against `143c0de`: shader-only near-fade
restoration in `crates/sim-render/src/mass_foliage.wgsl` plus this report. No
contract/canonical/CI/agent/build-config changes; Vite on 3001 (PID 765649) left
running; Drive conifer URL HTTP 200.

Conifer visibility now multiplies `near_fade = smoothstep(1.0, 3.5, distance_xz)`
into the existing far fade, using the existing alpha-test IGN dither discard
(no geometry scaling, no blending, legacy/bush untouched). Visibility stays 1
beyond 3.5 m and before the far fade; atlas SHA-256 unchanged.

Decision: **`test`** — accepted for product-owner reload/test on the live Drive
page. Per fast-spike rule, only quick status/listener/URL checks were run here;
the spike reports quick fmt/unit/clippy/wasm/build checks passing and no
Playwright run. No push/deploy/merge. Open question: is the 1..3.5 m near stipple
window right or should it be tuned?


## Round 6: widen conifer near fade stipple to 6 m

Date: 2027-01-01. Fast follow-up on `spike/conifer-cards-klamtii`; no
Playwright/browser automation, long suites, push, deploy, merge, or Vite
restart. Vite PID 765649 on port 3001 left running; rebuilt `web/pkg` returned
HTTP 200 on the Drive conifer URL.

### What changed

- In `crates/sim-render/src/mass_foliage.wgsl`, added a conifer-only near fade
  `conifer_near_fade = smoothstep(1.0, 6.0, distance_xz)` (inner edge kept at
  1.0 m, outer edge widened from 3.5 m to 6.0 m) and used
  `conifer_visibility = conifer_near_fade * far_fade`.
- Kept the legacy/bush `near_fade` at `smoothstep(1.0, 3.5, distance_xz)` so
  legacy/bush behavior is untouched.
- Everything else unchanged: far fade 98/135/175 m over last 38%, single
  camera-facing billboard per tree (2 tris), unique spaced placement, planted
  uv.y² wind at 0.16, 9% root sink, smoother four-stop bake, alpha-test IGN
  dither only (no scaling/blending/sorting), single unconditional textureSample
  before branches (Tint uniformity). No hard-coded tests referenced the near
  window; 103 unit tests pass unchanged.

### Quick verification (Round 6)

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 103 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** — rebuilt `web/pkg`; `web/track-import/main.js` restored before commit |
| `curl` on `http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer` | **200** |
| `git diff --check` | **PASS** |

Atlas untouched; SHA-256 remains
`4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`. No
Playwright/browser automation run per constraint.

### Risks / open questions (Round 6)

Near-fade IGN stipple now starts at 6 m rather than 3.5 m, so the stipple is
visible over a wider near range (still zero at normal distance beyond 6 m);
it may be too broad or still too narrow depending on the product-owner look
test. Round-4/5 risks (far fade fill cost, root sink, collision, XR/asset size)
remain.

**Recommendation:** `test` — live product-owner validation on Drive
`?trees=conifer` (Vite 3001).

## Architect sign-off (Round 6)

Date: 2027-01-01. Reviewed `b731bae` against `a1ab235`: shader-only conifer near
fade outer edge widened from 3.5 m to 6.0 m (`conifer_near_fade =
smoothstep(1.0, 6.0, distance_xz)`), legacy/bush near fade left at 3.5 m, plus
this report. No contract/canonical/CI/agent/build-config changes; Vite 3001 (PID
765649) left running; Drive conifer URL HTTP 200.

Decision: **`test`** — accepted for product-owner reload/test on the live Drive
page. Per fast-spike rule, only quick status/listener/URL checks were run here;
the spike reports fmt/unit/clippy/wasm/build passing and no Playwright run. No
push/deploy/merge. Open question: is the wider 1..6 m near stipple range right?


## Round 7: near crossed cards, far single billboard, trunk-centred cross

Date: 2027-01-01. Fast follow-up on `spike/conifer-cards-klamtii`; no
Playwright/browser automation, long suites, push, deploy, merge, or Vite
restart. Vite PID 765649 on port 3001 left running; rebuilt `web/pkg` returned
HTTP 200 on the Drive conifer URL.

### What changed

**Near two-card cross / far single card + hysteresis:**

- `add_mass_tree` emits two cards per tree at the exact same centre/width/
  height: card 0 is the camera-facing Y-billboard (yaw = tree base yaw), card 1
  is a fixed perpendicular plane at `tree_yaw + 90°` (`phase + FRAC_PI_2`).
  Both use the **same tree variant/atlas cell** so the two baked trunks overlap
  into one trunk at the shared vertical axis.
- Restored near/far hysteresis thresholds in `ConiferQuality`: High `55/45 m`,
  Medium `42/34 m`, Low `28/22 m` (`far_enter`/`far_exit`), and restored CPU
  per-tree far flags in `MassFoliageGpu` (`conifer_cpu_instances`,
  `conifer_far_flags`, `update_tiers` writing `tint_phase.b` with 4-byte writes
  on flips or one bulk upload when >64 trees flip). `MassUniform` carries
  `tier_params` (enter/exit).
- Shader: card 0 is always the camera-facing billboard (no orientation pop);
  card 1 is the fixed crossed plane and uses the same trunk offset. Card 1
  dissolves across the hysteresis band via
  `clamp((far_enter - distance) / (far_enter - far_exit), 0, 1)` multiplied into
  the existing alpha-test IGN dither visibility, and collapses only once the
  far flag is set and `distance >= far_enter`. Far trees are one 2-tri
  billboard; near trees are 4 tris. Far fade 98/135/175 m over final 38% and
  near fade 1..6 m stipple remain, combined multiplicatively with card-1
  dissolve. No geometry scaling, no blending/sorting, constant card size,
  single unconditional textureSample before branches (Tint uniformity).
- Wind/sway frame remains the shared tree yaw (`tint_phase.r`) with `uv.y²`
  weight and `CONIFER_WIND_SPEED = 0.16`, so both cards sway together (no
  shear). Root sink 9% is applied to the shared centre used by both cards.
- Metrics restored/updated: `activeTrees` = near + far trees;
  `activeInstances` = near×2 + far cards; `visibleTriangles` = near×4 + far×2;
  `nearTrees`/`farTrees`/`nearCards`/`farCards`/`farEnter`/`farExit` exposed in
  style-spike HUD/`style_info` and Drive `tree_info`. Focused Playwright specs
  updated for the restored formulas (not run per constraint).

**Crossed correctly at tree centre / trunk axis check:**

- Verified the baked Klamtii trunk is **not** at image centre: scanning brown
  trunk texels near the base (cell rows 35..80 from the tree bottom) across all
  four atlas cells gives median x = 240..242 px in the 512 px cell (mean
  ~241 px), while image centre is 256 px. The trunk axis is ~15 px (~2.9% of
  card width) left of image centre.
- Added shader trunk correction: each card shifts its quad along its own
  horizontal `right` axis by `(0.5 - 0.470703125) * cardWidth` (`241/512 =
  0.470703125`, offset ≈ `0.0293 × width`, ~0.187 m at full 6.4 m width). At
  image u = 241/512 the painted trunk column maps to local horizontal offset
  zero in both planes, so both trunks and the cross axis pass through the
  shared `base + Y*(card_h*0.5 - root_sink)` tree centre. Card 1 yaw is exactly
  `card0_yaw + 90°`.
- Added unit tests: `conifer_tree_emits_two_cards_sharing_centre_and_variant`
  (exact shared centre/width/height/variant, 90° yaw, card index/flags),
  `conifer_cards_are_sunk_to_hide_the_root_flare` (both cards),
  `conifer_quality_hysteresis_dissolve_and_density_scaling` (thresholds,
  hysteresis selector, card-1 dissolve, max distances/density),
  `baked_klamtii_trunk_axis_is_off_image_centre` (measured trunk median vs
  constant offset); placement test now expects 16 trees × 2 cards = 32
  instances and pairwise tree-centre spacing. 104 sim-render tests pass.
- Atlas/bake untouched: SHA-256 remains
  `4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`.

### Quick verification (Round 7)

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 104 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** — rebuilt `web/pkg`; `web/track-import/main.js` restored before commit |
| `curl` on `http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer` | **200** |
| `git diff --check` | **PASS** |

Per constraint, no Playwright/test:viewer/browser automation was run; live
product-owner validation is on Vite 3001.

### Risks (Round 7)

- Near trees now render 2 cards (4 tris) up to 55/42/28 m before collapsing to
  one card; near fill/overdraw increases slightly, still bounded by unique
  spaced pool and layer quality scaling.
- Card-1 dissolve is a spatial dither band plus alpha-test; at threshold edges
  it may be visible if inspected closely, though card 0 never reorients.
- Same variant on both cards keeps trunks overlapped; if future variants have
  different trunk offsets the single `241/512` offset would need per-variant
  calibration (currently all 4 cells are 240..242 px).
- Existing risks remain: root-sink tuning, old `col_prop` collision vs
  visual-only trees, XR/legacy external path, far fade fill cost, ~7.7 MB wasm.

### Recommendation / open questions (Round 7)

**`test`** — live product-owner validation on Drive `?trees=conifer` (Vite
3001). Open questions: are the restored 55/45, 42/34, 28/22 m near/far
thresholds right for the crossed-card look and card-1 dissolve? Is the single
`241/512` trunk offset visually exact enough? Are two near cards worth the
extra near fill?

## Architect sign-off (Round 7)

Date: 2027-01-01. Reviewed `7abbaaa` against `8b0765f`. Scope: near crossed-card
restoration in `crates/sim-render/src/{vegetation.rs,mass_foliage.wgsl,
renderer.rs,presentation.rs,lib.rs}`, style-spike HUD/tests, Drive conifer test
metrics, and this report. No contract/canonical/CI/agent/build-config changes;
Vite 3001 (PID 765649) left running; Drive conifer URL HTTP 200; bake/atlas hash
unchanged (`4770a279...`).

Near trees now use card 0 (camera-facing) + card 1 (fixed 90-degree plane)
sharing the exact centre, size and variant, with a measured `(0.5 - 241/512)`
horizontal offset so the painted trunk axis coincides with the cross centre;
card 1 dissolves across the restored 55/45, 42/34, 28/22 m hysteresis bands and
collapses far, leaving the single camera-facing far card. Unique spacing,
root sink, planted wind, 1..6 m near stipple, far fade, and smoother bake remain.

Decision: **`test`** — accepted for product-owner reload/test on the live Drive
page. Per fast-spike rule only quick status/listener/URL checks were run here;
the spike reports fmt/unit (104)/clippy/wasm/build passing and no Playwright run.
No push/deploy/merge. Open questions: thresholds, trunk-axis fit on all variants,
near-card fill cost, and 1..6 m stipple with crossed cards.


## Round 8: near cross always perpendicular (fixed world yaw pair)

Date: 2027-01-01. Fast follow-up on `spike/conifer-cards-klamtii`; no
Playwright/browser automation, long suites, push, deploy, merge, or Vite
restart. Vite PID 765649 on port 3001 left running; rebuilt `web/pkg` returned
HTTP 200 on the Drive conifer URL.

### What changed

- `crates/sim-render/src/mass_foliage.wgsl`: near conifer trees now render a
  **fixed world-yaw perpendicular pair**: card 0 is the fixed plane at the
  tree base yaw (`shape.z = tree_yaw`), card 1 is the fixed plane at
  `tree_yaw + 90°` (`shape.z = tree_yaw + FRAC_PI_2`). Neither near card
  follows the camera, so the pair is always an exact 90° cross through the
  shared tree/trunk centre (same centre, width, height, variant, trunk-axis
  offset, root sink, shared tree-yaw wind frame).
- Far trees: card 0 switches to the camera-facing Y-billboard only when the
  CPU hysteresis far flag is set (and stays camera-facing while far); card 1
  stays the fixed perpendicular plane and dissolves across the hysteresis band
  via the existing alpha-test IGN dither, then collapses at/after `far_enter`.
  Thresholds remain High 55/45 m, Medium 42/34 m, Low 28/22 m. Far fade
  98/135/175 m over final 38%, near fade stipple 1..6 m, unique 4.6 m spacing,
  single variant per tree, measured `241/512` trunk offset, planted uv.y² wind
  at 0.16, 9% root sink, and smoother bake are unchanged.
- Remaining pop risk: card 0 reorients from fixed world yaw to camera-facing
  at the far threshold (`far_enter`) and back at `far_exit`. At `far_enter`
  card 1 has already dissolved to zero, so the change occurs on the remaining
  small single card; on return it snaps back at `far_exit` while card 1 is
  already fully visible. Both happen at 22–55 m (tree small), but a subtle
  orientation snap may still be perceptible under close inspection; this is
  the trade-off for an always-perpendicular near cross.
- Added unit test `near_cross_is_a_fixed_world_yaw_perpendicular_pair` across
  12 trees verifying card 0 yaw = tree yaw, card 1 yaw = tree yaw + 90°
  exactly, and shared tree yaw; existing shared-centre/variant, shared root
  sink, hysteresis/dissolve, trunk-axis measurement, spacing, and legacy tests
  remain. Metrics/HUD/tree_info formulas unchanged from round 7.

### Quick verification (Round 8)

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 105 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (only pre-existing `workspace.rust-version` manifest warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PASS** — rebuilt `web/pkg`; `web/track-import/main.js` restored before commit |
| `curl` on `http://127.0.0.1:3001/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&trees=conifer` | **200** |
| `git diff --check` | **PASS** |

Atlas/bake untouched; SHA-256 remains
`4770a27979c1e383af562fcbb45a3a55a8a147ba5bb8ac68b5179f67cdf5c9d8`. No
Playwright/browser automation run per constraint.

### Risks / open questions (Round 8)

- Near crossed pair is fixed world yaw, so a tree viewed exactly edge-on to one
  plane relies on the perpendicular plane (expected 90° cross trade-off).
- Card 0 orientation snap at far threshold/exit remains the main possible pop;
  thresholds could be retuned or card 0 could be cross-faded if product-owner
  testing notices it.
- Existing round-7 risks remain (near fill of two cards, root-sink tuning, old
  `col_prop` collision, XR/legacy path, far fade fill cost, ~7.7 MB wasm).

**Recommendation:** `test` — live product-owner validation on Drive
`?trees=conifer` (Vite 3001). Open questions: does the fixed perpendicular near
cross look better in motion, and is any far-threshold card-0 orientation snap
acceptable?

## Architect sign-off (Round 8)

Date: 2027-01-01. Reviewed `21d7be2` against `5551da1`: shader/vegetation-only
change making the near conifer cross a fixed world-yaw pair (card 0 = tree yaw,
card 1 = tree yaw + 90° exactly) through the shared trunk centre, with far card
0 switching to camera-facing only when the hysteresis far flag is set; plus
report. No contract/canonical/CI/agent/build-config changes; Vite 3001 (PID
765649) left running; Drive conifer URL HTTP 200; atlas hash unchanged
(`4770a279...`).

Decision: **`test`** — accepted for product-owner reload/test on the live Drive
page. Per fast-spike rule, only quick status/listener/URL checks were run here;
the spike reports fmt/unit (105)/clippy/wasm/build passing and no Playwright run.
No push/deploy/merge. Open questions: whether the fixed perpendicular near cross
looks better, whether the card-0 orientation snap at the far threshold is
acceptable, and whether thresholds still fit.


## Promotion (2027-01-01)

Spike accepted by the product owner and promoted through ADR-0035 on
`feat/conifer-card-trees` (not by merging the spike branch). The Klamtii card
system, authored `trees` placement export, track-pack `tree_placements`
encoding, Drive authored-tree rendering, track-ed preview/export card trees and
the regenerated Loop Spline Point Terrain fixture are the production outcome.
Findings and round 1-8 verification remain above for history.
