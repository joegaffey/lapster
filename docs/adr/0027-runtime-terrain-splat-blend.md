# 0027. Runtime terrain splat blend for imported dirt and grass

- Status: Accepted
- Date: 2026-12-01
- Deciders: architect, product owner (technical)
- Related: ADR-0023, ADR-0026, `docs/tech-debt.md`,
  `crates/sim-render/src/scene.rs`, `crates/sim-render/src/renderer.rs`,
  `crates/sim-render/src/track.wgsl`

## Context

Imported tracks model dirt and grass as separate meshes that share a boundary.
The shader's track-ribbon blend only sees a single mesh, so imported surfaces
needed a separate transition. The previous generated
`surface_dirt_grass_blend` mesh used flat vertex colours interpolated from tan
dirt to green grass, lifted above the surfaces and faded with screen-space
coverage.

That produced two visible problems:

- the RGB midpoint of tan and green is a light olive/yellow third colour, and
- the band's outer geometry/coverage boundary remained a visible edge.

A Three.js lab using the actual spline-track GLB and embedded textures showed
that a world-space splat mask generated from the real dirt/grass triangles,
combined with both textures in the fragment shader, removes both problems.

## Decision

1. Remove the generated vertex-colour transition band and its fade path.
2. Generate a runtime terrain mask at scene build from the actual imported
   dirt/grass meshes:
   - identify the dirt and grass surface pairs and their base-colour textures,
   - compute their world XZ bounds,
   - rasterise a linear mask (grass = 1, dirt = 0) at roughly 0.25 m/px,
     clamped to 512–2048, and blur the seam by about 0.7 m.
3. Give both dirt and grass meshes the same terrain blend metadata: dirt base
   texture, grass secondary texture, mask texture, and mask world bounds.
4. Extend the mesh texture bind group with a secondary texture and a
   clamp-to-edge linear mask sampler. Non-terrain meshes bind harmless
   defaults.
5. Extend the model uniform and WGSL `Model` with a terrain flag and mask
   bounds. In `fs_mesh`, sample both textures, read the world-space mask, add
   subtle world-space noise, and mix the textured colours. Do not interpolate a
   flat vertex colour.
6. Keep the existing track-ribbon smoothstep + noise blend for procedural and
   single-ribbon meshes.

This is a runtime scene change only. It does not change the asset schema, pack
format, or track compiler.

## Consequences

### Positive

- Removes the flat yellow third colour; both sides keep their real texture.
- Removes the band geometry and its outer edge.
- Works on the actual imported spline-track meshes without an asset rebuild.
- The mask is deterministic and generated once per scene.

### Negative / risks

- The mask is a new texture per scene (512–2048², RGBA8) and is currently
  uploaded separately for the dirt and grass bind groups.
- Mask generation is CPU work at load; resolution and blur are fixed constants.
- The blend assumes the dirt and grass meshes use compatible texture UVs. The
  mask itself is world-space, but the two textures still use each mesh's UVs.
- Alpha blending, baked splat maps, and an optimized shared-mask bind group are
  not implemented.

## Alternatives considered

- **Tune the flat band colours.** Rejected: any RGB interpolation between tan
  dirt and green grass still passes through a third hue, and the band edge
  remains.
- **Alpha-blend the band.** Rejected for now: requires a blended pipeline,
  ordering/depth work, and still needs a texture-space colour source.
- **Bake a splat mask in the track pack.** Deferred: would require an asset
  schema/compiler change. Revisit if runtime mask cost or resolution becomes a
  problem on large tracks or Quest.
- **Merge dirt/grass meshes into one terrain mesh.** Deferred: larger geometry
  and asset-pipeline change; the dual-texture material already removes the
  visible band.

## Follow-up

- Share one mask bind group between the paired dirt/grass meshes instead of
  uploading it twice.
- Test the blend on other imported tracks and camera angles.
- Measure mask generation time and GPU memory on Quest-class hardware.
- Consider a baked splat map if runtime resolution or memory becomes limiting.
