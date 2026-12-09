---
name: vehicle-mesh-cleanup
description: Clean, split, mirror, join, and export vehicle body meshes in the Car Model Lab browser viewer. Use for undercarriage selection, bumper halves, centerline seams, profile bridges, material preservation, and GLB export of car models.
---

# Vehicle mesh cleanup

Procedural workflow for cleaning and preparing vehicle body meshes in the Car
Model Lab. The viewer is a local browser/Three.js editor backed by a local
version store; it is not Blender and not part of the static site build.

## When to use

Use this skill when the task is about:

- splitting a car body into `+X`/`-X` halves at the centerline,
- mirroring one half to rebuild the other,
- cleaning or separating undercarriage, bumpers, sills, or wheel arches,
- closing or lofting a profile seam with bridge faces,
- joining or separating parts while preserving materials,
- exporting a full vehicle GLB or a per-version GLB for production.

Detailed viewer/API mechanics: [references/car-viewer-workflow.md](references/car-viewer-workflow.md)
Geometry, material, and validation rules: [references/mesh-cleanup-rules.md](references/mesh-cleanup-rules.md)

## Preconditions

1. Check the current version from the store before touching geometry:
   `GET /api/model` and note `currentId`, `versions`, `projectName`.
2. Confirm which model is loaded. A selection snapshot from a previous version
   is stale and must not be applied to the current one.
3. Verify the active part and selected side (`+X` or `-X`) before any split,
   mirror, or bridge. Do not assume the last active part.
4. Back up `.data/` (copy the directory) before destructive edits, because the
   version store holds the only history. Never commit `.data/`.
5. If the shared checkout has other agents' changes, work in a separate
   feature worktree for this tool.

## Checklist workflow

Work in this order, checking after each step:

1. **Inspect** — load the version, read mesh/triangle/material counts, boxes,
   and hidden parts. Identify the seam or half you will edit.
2. **Plan the part operation** — decide split, mirror, separate, join, move
   faces, or delete faces. Confirm the target part and side.
3. **Preview** — use the viewer's preview/solo/what-if controls for destructive
   geometry before saving.
4. **Validate** — triangle count, bounds, normals, seams, duplicate and
   degenerate triangles, no unexpected caps, no console errors.
5. **Save a new version** — only when the user expects persistence. Give it a
   clear label; never overwrite or delete an existing version.
6. **Export** — full scene GLB (or a specific version GLB) for handoff.

## Defaults

- Browser/Three.js in the local viewer; local preview.
- No Blender unless the user explicitly asks.
- Keep the existing scene graph, names, transforms, materials, and hidden
  parts.
- Prefer reversible, labelled versions over in-place destructive saves.

## Centerline and mirror rules

- The model is split at the centerline `x = 0` into `+X` and `-X` parts.
- Edit one half, then mirror it to replace the opposite side; keep both halves
  consistent.
- Split only parts that span the centerline; leave parts already on one side
  alone.
- **No center cap by default.** An uncapped seam is intentionally open. Add a
  cap only when the user asks for a closed volume.

## Geometry rules

- **Profile bridges:** collect the inner boundary edges of the open seam,
  dedupe vertices by quantized coordinate, then loft to `x = 0` (or to the
  mirrored half). Duplicate boundary edges produce overlapping, flickering
  bridge faces.
- After bridging, **compact unused vertices**, recompute normals, and test for
  duplicate/degenerate triangles and out-of-range bounds.
- When mirroring, remove stale opposite-side parts and unused vertices rather
  than leaving both copies visible.
- **Materials:** preserve names, colours, transparency, and opacity. Shared
  materials are auto-recoloured by the viewer, so **clone a shared material
  before changing** its colour. A flat colour is an untextured matte standard
  material.
- **Full export uses `onlyVisible: false`** so hidden parts are included. Part
  export and version download are separate operations.

## Validation

- `npx tsc --noEmit` passes.
- Open the viewer in a browser and exercise the change; check the console for
  errors.
- Part count, triangle count, and world bounds are as expected.
- No duplicate or degenerate triangles; no unintended center caps.
- Normals and seams are correct; mirrored halves align.
- `GET /api/model` shows the same current version you expect (no drift) and no
  unintended save occurred.
- If using Playwright/browser checks, assert on the rendered scene and the
  version store state, not only on the DOM.

## Gotchas

- **Concurrent saves / current-version drift:** the user or another session may
  save while you work. Re-check `GET /api/model` and reload before saving.
- **Stale selection snapshots** reference an old version; re-select after any
  version change.
- **Duplicate boundary edges** cause overlapping bridge faces and flicker.
- **Unused opposite-side vertices** inflate counts after mirroring; compact
  them.
- **Shared materials get auto-recoloured** when several parts use them; clone
  before editing.
- **Dynamic Three imports** can emit warnings; confirm they are not load
  failures.
- **Long export filenames** are sanitized and truncated; keep labels short and
  descriptive.
- **`.data` history is not in the GLB:** exporting a version does not carry the
  version list.
- **HMR/reload may clear the selection**; verify the active part after a reload.
- **No center cap means an open seam**; do not "fix" it unless a closed volume
  is requested.

## Handoff

- Full-scene GLB for production: `onlyVisible: false`, includes hidden parts.
- Per-version GLB download: read-only, does not switch the current version.
- `.data/` backup: copy the directory; it is the local history and is
  gitignored.
- Production bake: GLB → `fixtures/cars/` → `asset-compiler` `.sima` → register
  in `web/src/ui/car-selection.ts`. `.sima` is runtime, not editable source.
