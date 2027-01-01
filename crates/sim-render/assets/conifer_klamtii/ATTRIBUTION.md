# Klamtii conifer card assets

Source: **Klamtii Tree Sprites** — https://klamtii.itch.io/tree-sprites

The package's permissive custom license is reproduced verbatim in
[`LICENSE.txt`](LICENSE.txt) and the original package notes in
[`README.txt`](README.txt). It allows copying, modifying, distributing, and
deriving works, including commercial use, without asking permission; credit is
appreciated but not required. No warranty or liability is provided.

We use only the conifer groups A (full fir) and B (slim spruce). The
instruction diagram `tree_cross.png`, broadleaf/hardwood groups, birch, and
dead/winter groups are not used. Source PNGs are kept in `source/` so
`bake_klamtii.py` (Python standard library only) can reproduce
`conifer_atlas_left.rgba` byte-for-byte.

## Cell mapping

| Atlas cell | Position | Source PNG | Treatment |
|---|---|---|---|
| 0 | left/top (2x2 quadrant) | `source/tree_a0001.png` | Graded green full fir |
| 1 | right/top | `source/tree_a0002.png` | Graded green full fir |
| 2 | left/bottom | `source/tree_b0001.png` | Graded green slim spruce |
| 3 | right/bottom | `source/tree_a0003.png` | Derived gold regrade |

`conifer_atlas_left.rgba` is 1024x1024 RGBA (the left half of the runtime
2048x1024 vegetation atlas) laid out as four 512x512 cells. Row 0 of each cell
is the tree base (card `v = 0`), matching the atlas UV convention.

## Stylization

The raw Klamtii renders are dark, photoreal CGI. `bake_klamtii.py`:

1. converts source luminance to a per-sprite normalized 0..1 range,
2. masks and blurs it (radius 10) over the valid alpha silhouette so the tone
   follows bough masses instead of individual needles or bright clumps,
3. maps foliage and trunk along a gentle continuous four-stop palette gradient
   (natural deep/sage greens, warm wood, soft amber/olive gold) with smoothstep
   segments over wide luminance ramps — no hard cel plateaus — plus a subtle
   high-frequency detail modulation,
4. tightens the cutout alpha with a smoothstep between 0.10 and 0.72, and
5. bleeds graded edge colour 24 px into transparent texels (and fills the
   remainder with the sprite average) so sRGB mip downsampling cannot pull
   black into alpha-test edges.

The shader keeps an unlit, cheap alpha-test conifer path (`alphaTest 0.2`), so
the baked painterly/cel shading is the whole look; no runtime toon ramp or PBR
is needed.
