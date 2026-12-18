# 0033. Per-car visual calibration metadata

- Status: accepted
- Date: 2026-12-17
- Deciders: architect, @joegaffey
- Related: `crates/sim-types/src/asset.rs`, `web/src/assets/types.ts`,
  `agents/contracts.md`, TD-0015

## Context

Car camera shots, cockpit dial placement, and the planar collision box are
currently derived from heuristics or kept in browser-local console overrides:

- cockpit/bonnet camera defaults come from `CameraTuning` plus mass/interior
  heuristics;
- drain/dial offsets live in a hardcoded web map or localStorage;
- the collision box is derived from the baked visual AABB plus a fixed skin;
- the dev menu's tuning controls are global and local-only, not per-car pack
  metadata.

That makes per-car calibration awkward to reproduce and easy to lose. A
dev-only visual calibration tool needs a small, additive per-car contract that
can be edited live and then baked into the pack for all users.

## Decision

1. **Add additive optional `AssetManifest.calibration: Option<CarCalibration>`.**
   All nested fields are optional and omitted when absent. Existing packs and
   `SCHEMA_VERSION` remain valid; old packs behave exactly as before.
   `CarCalibration` carries:
   - `cockpit_camera` and `bonnet_camera`: car-local third-person/cockpit camera
     shots (`eye`, `target`, `fov_y`);
   - `dash`: per-dial `speed`, `rpm`, and `gear` translation offsets;
   - `collision_box`: planar XZ `half_width`, `half_length`, `center_x`,
     `center_z`.
   The manifest JSON uses snake_case, mirrored in
   `web/src/assets/types.ts`.

2. **Explicit calibration wins over heuristics.** When a pack contains
   calibration values, the renderer and physics worker use them instead of the
   derived cockpit/bonnet shot, hardcoded dial fallback, or AABB+skin box.
   Missing fields fall back to the existing behavior. A calibrated collision
   box is the effective box (no extra `COLLISION_SKIN` is added).

3. **`asset-compiler bake-glb --calibration <file>` bakes it into the pack.**
   The calibration file is the same JSON shape as `CarCalibration`; validation
   rejects non-finite values and non-positive half extents. Calibration bytes
   are folded into `source_hash`.

4. **A dev-only Car Calibration tool edits and exports it.** The tool lives in
   the Drive dev surface (`?dev=1`), switches camera modes, exposes live
   cockpit/bonnet shot, dash dial, and collision-box controls (including a
   top-down draggable/resizable box pad linked to the live 3D collision
   wireframe), and emits `calibration.json` for the fixture. It remains local
   and separate from the static production UI; the checked-in JSON and baked
   pack are the durable source.

## Consequences

### Positive

- Per-car calibration is reproducible, reviewable, and shared by all users.
- No schema bump: legacy packs stay readable and existing heuristics remain
  fallbacks.
- Camera, dash, and collision calibration share one import/bake workflow.

### Negative / risks

- The calibration JSON can drift from the mesh if the model is replaced; the
  tool and fixture workflow must be rerun after geometry changes.
- Two runtime paths (renderer and worker) must read the same collision-box
  calibration; tests cover both.
- Per-car calibration is limited to car-local shots and dial offsets; chase and
  isometric tuning remain global dev tuning fields.

## Alternatives considered

- **Extend `CarTuning` / `lapster/setup@1`.** Rejected: camera/dash/box are
  visual asset calibration, not physics tuning, and would require setup UI
  changes for non-physics values.
- **A new pack chunk.** Deferred: a chunk would need schema/version and loader
  work for a small optional JSON field; additive manifest metadata matches
  existing category/differential precedent.
- **Keep localStorage/console overrides.** Rejected: values do not persist for
  other users or builds.

## Follow-up

- Add per-car calibration JSON files for cars after visual tuning; Skort and
  67GP cars can migrate off hardcoded offsets once calibrated.
- Revisit chase/isometric per-car calibration if global tuning proves
  insufficient.
