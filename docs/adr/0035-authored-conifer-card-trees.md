# 0035. Authored conifer billboard card trees

- Status: accepted
- Date: 2027-01-01
- Deciders: architect, @joegaffey
- Related: `agents/contracts.md`, `docs/spikes/conifer-cards-klamtii.md`,
  `web/track-ed-src/docs/contracts/lapster-glb-track.md`,
  `crates/track-pack/src/lib.rs`, `crates/sim-render/src/{scene.rs,vegetation.rs,mass_foliage.wgsl,renderer.rs}`,
  `web/track-ed-src/src/{kernel/conifer.ts,app/scene/overlays.ts,export/lapster/glb.ts}`

## Context

The conifer-billboards and Klamtii conifer-card spikes proved a low-cost,
stylized semi-realistic card tree system for volume on low-end devices: 512 px
Klamtii fir/spruce cells graded to a four-stop sage/amber palette, one
camera-facing billboard per far tree, a fixed 90-degree two-card cross for
nearer trees, near/far hysteresis, ordered-dither near/far fades, a 9% root
sink and a planted gentle wind. The generated Loop Spline Point Terrain track
and the track-ed preview/export still author 3D layered conifer geometry
(`prop_tree_*`) instead, so the editor and generated track do not match the
approved card look.

The product owner accepted the spike and asked to document the findings and
replace the 3D trees in the editor and generated track with the new trees.

## Decision

1. **Klamtii graded cards are the production conifer art.** The four 512x512
   cells (three green + one derived gold, ~25% gold) from the permissively
   licensed Klamtii Tree Sprites pack (groups A/B) live in
   `crates/sim-render/assets/conifer_klamtii/` with licence, readme,
   attribution, source PNGs and the reproducible stdlib baker. Credit/provenance
   is recorded in `THIRD_PARTY_NOTICES.md` and track-ed's notices (attribution
   is optional under the licence).

2. **Authored tree placements replace 3D tree geometry.** track-ed's
   `lapster-glb-track` profile emits an optional top-level `trees` array in
   `track.json` and no longer exports 3D `prop_tree_*` visual nodes/materials.
   Each entry is:
   - `position: [x, y, z]` — tree base on the ground, in track coordinates;
   - `yaw: number` — radians, card-0 world yaw (card 1 is yaw + 90°);
   - `width: number`, `height: number` — card size in metres;
   - `variant: 0..3` — Klamtii atlas cell (3 = derived gold).

   Tree runs keep their existing authored placements, spacing, jitter, scale
   variation and trunk-only collision. `col_prop` continues to carry the tree
   trunk collision at the same base positions. The track-ed preview renders the
   same Klamtii card pair (fixed perpendicular cross, shared centre, root sink)
   so the editor matches the generated track.

3. **`track-pack` carries placements without a pack schema bump.** The GLB track
   importer accepts the optional `trees` array, validates finite values,
   positive width/height and `variant <= 3`, and appends a synthetic
   `tree_placements` visual mesh to the existing `TrackVisual`:
   - three duplicate vertices per tree (one degenerate triangle);
   - `position` = base position;
   - `normal` = `[width_m, height_m, variant]` (raw, not unit-normalised);
   - `uv` = `[yaw_rad, 0]`;
   - a `tree_placements` material with no texture.

   No canonical pack structures, chunks or `SCHEMA_VERSION` (4) change. Packs
   without the synthetic mesh behave exactly as before; old Lapster builds see
   only a degenerate invisible mesh. The encoding is an internal
   track-pack/sim-render convention; the shared interface is documented in
   `agents/contracts.md`.

4. **`sim-render` renders authored trees with the approved conifer cards.**
   For production scenes (Drive and TrackViewer), `sim-render` detects
   `tree_placements`, omits it from draw calls and builds the `MassFoliage` tree
   instances directly from the encoded placements (two cards per tree: card 0
   fixed world yaw, card 1 fixed at yaw + 90°, same variant/centre/size,
   trunk-centred cross offset, 9% root sink, planted `uv.y²` wind, near/far
   camera-facing/single-card hysteresis, 1..6 m near dither, far dither fade).
   Drive renders these authored card trees by default when the pack contains
   placements; it no longer relies on runtime-random conifers for generated
   tracks. The `?trees=conifer` procedural mass mode remains available for
   tracks without authored placements and for the style-spike page; authored
   placements take precedence.

5. **Generated track and editor are updated together.** Loop Spline Point
   Terrain is re-exported through track-ed (no `prop_tree_*`, `trees` present,
   same `col_prop` trunk collision) and re-baked with `asset-compiler
   bake-glb-track`. The track-ed preview replaces the 3D conifer foliage with
   the Klamtii card cross and ships the baked atlas for preview only (the
   runtime uses its own embedded atlas).

## Consequences

### Positive

- Editor preview, generated track and game display the same card conifers;
  authored tree placement and trunk collision stay aligned.
- `sim-render` keeps one instanced, alpha-test, tiered card path for both the
  spike and production authored trees.
- No pack schema/version bump; old packs and old Lapster builds remain
  compatible.

### Negative / risks

- The runtime atlas is still a 4 MB raw RGBA embedded via `include_bytes!`
  (~7.7 MB optimized wasm). Compressing or async-loading it is a follow-up.
- track-ed keeps a copy of the baked 1024x1024 atlas PNG for preview; it must
  stay hash-synced with the runtime atlas.
- Old generated tracks that still contain 3D `prop_tree_*` meshes keep their
  old look until re-exported; the `?trees=conifer` flag can still replace them
  procedurally.
- The single-billboard far tier and fixed 90° near cross are a visual tradeoff
  (edge-on near views rely on the perpendicular card), and authored tree counts
  do not scale down with the tree-mass density slider.
- XR/external rendering follows the same scene but tier hysteresis uses the
  main camera eye; revisit per-eye selection when mass foliage is used in
  stereo XR.

## Alternatives considered

- **Keep exporting `tree_cards` billboard meshes with the atlas texture in GLB.**
  Rejected: static single billboards lose the approved fixed cross/far tier,
  wind, fades and root sink, and would require custom vertex encodings and
  texture bloat in every track pack.
- **Add a new asset-pack chunk / contract field for trees.** Rejected: would
  change the pack schema or require a new chunk version; the synthetic
  `tree_placements` mesh uses existing `TrackVisual` buffers with no contract
  bump.
- **Keep runtime-random mass conifers and drop authored trees.** Rejected:
  loses authored placement and mismatches trunk collision and the editor
  preview.
- **Keep 3D layered conifers.** Rejected: heavier geometry and the product
  owner wants the approved card look in editor and generated track.

## Follow-up

- Compress or async-load the Klamtii atlas to reduce wasm size.
- Keep track-ed preview atlas and runtime atlas hash-synced.
- Per-eye tier hysteresis if mass foliage enters stereo XR.
- Decide whether old generated tracks should be re-exported or rely on the
  procedural conifer flag.
