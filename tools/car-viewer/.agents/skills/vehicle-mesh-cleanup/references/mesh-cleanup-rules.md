# Mesh cleanup rules

Geometry, material, and validation rules for vehicle body meshes in the Car
Model Lab. All work happens in the local browser/Three.js viewer.

## Coordinate contract

- Units: **metres**.
- `+Y` is up.
- `-Z` is forward (the direction the car faces).
- `+X` is right.

Ground contact is snapped to `Y = 0`; dimensions are reported in metres. Keep
this contract when moving parts, mirroring, or joining so the model stays
consistent with the asset pipeline.

## Part topology rules

- Split the body at the centerline `x = 0` into `+X` and `-X` parts.
- Only split parts whose bounds span the centerline; single-side parts stay
  as-is.
- Do not add a center cap unless the user explicitly asks for a closed volume.
  The default open seam at `x = 0` is intentional.
- Edit one half, then mirror it to replace the opposite half. Remove stale
  opposite-side geometry rather than leaving duplicates.
- Preserve part names, transforms, and hidden flags unless the task changes
  them.

## Profile bridge procedure

Use this to close or loft an open seam, for example between a bumper half and
the body.

1. Identify the **inner boundary edges** of the open profile. An edge is a
   boundary edge when it is referenced by exactly one triangle.
2. **Dedupe vertices by coordinate**, not by index. Quantize positions (e.g.
   round to `1e-5`) and map equal positions to one canonical vertex. Duplicate
   boundary edges at the same location are a common cause of overlapping faces.
3. Order the boundary into a loop, then **build the loft**:
   - to `x = 0` for a centerline seam, or
   - to the mirrored half for a side seam.
4. Triangulate the loft. Orient faces consistently with the adjacent surface
   normals (flip if the new normal opposes the reference).
5. **Compact vertices**: drop vertices no longer referenced by any triangle and
   remap indices.
6. **Recompute normals** and bounding box/sphere.
7. **Test**:
   - no duplicate triangles (same three positions),
   - no degenerate triangles (near-zero area),
   - no out-of-range bounds,
   - no unexpected center caps,
   - consistent winding and normals.

## Material rules

- Preserve material **names**, **colours**, **transparency**, and **opacity**.
- Shared materials are recoloured for every part that uses them. **Clone a
  shared material before changing** its colour, then assign the clone to the
  one part.
- A "flat" colour is an untextured matte standard material (no maps). It
  intentionally replaces the part's textures.
- When separating or mirroring parts, clone the material for the new mesh so
  edits do not leak back to the source part.
- Full export keeps every part; `onlyVisible: false` includes hidden parts.
  Do not rely on visibility to drop geometry from a full export.

## Validation checklist

- [ ] `npx tsc --noEmit` passes.
- [ ] Viewer loads with no console errors (dynamic import warnings are checked,
      not ignored blindly).
- [ ] Part count and names are as expected.
- [ ] Triangle count matches the intended budget.
- [ ] World bounds are sane (metres, `+Y` up, `-Z` forward, `+X` right).
- [ ] No duplicate or degenerate triangles.
- [ ] No unintended center caps; seams are open by design.
- [ ] Normals point outward; mirrored halves align at the centerline.
- [ ] Materials retain name, colour, transparency, and opacity.
- [ ] `GET /api/model` shows the expected current version and no stray save.
- [ ] Selection/version IDs match the current version.

## Common failure modes

- **Duplicate bridge faces / flicker:** boundary edges were not deduped by
  coordinate, so the loft covered the same span twice. Merge canonical vertices
  and rebuild.
- **Seam self-intersection:** the boundary loop was traversed in the wrong
  order, or the loft crossed the centerline. Re-order the loop and clamp to
  `x = 0`.
- **Stale selection:** the selection snapshot belongs to an older version.
  Reload the current version and re-select.
- **Unused opposite-side vertices:** mirroring left orphaned vertices, inflating
  counts. Compact unused vertices.
- **Recoloured shared material:** editing a material reused by several parts
  changed them all. Clone the material per part.
- **Overlong export filename:** long labels are sanitized and truncated; keep
  labels short and descriptive.
- **Open seam treated as a bug:** with no center cap the seam is meant to be
  open. Only cap when a closed volume is requested.
