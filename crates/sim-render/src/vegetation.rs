use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use sim_core::TrackCollider;
use sim_types::{TrackCollision, TrackMetadata, TrackVisual};

use crate::scene::{MeshData, MeshVertex, SceneTexture};

const MAX_TREES: usize = 800;
const MAX_BUSHES: usize = 900;
const TREE_GROUP_CAPS: [usize; 3] = [320, 240, 240];
const BUSH_GROUP_CAPS: [usize; 3] = [360, 270, 270];
const TREE_SPACING_SQ: f32 = 4.6 * 4.6;
const BUSH_SPACING_SQ: f32 = 2.4 * 2.4;
const TRACK_RADIUS: f32 = 800.0;
const MAX_VERGE_DISTANCE: f32 = 35.0;
const GRASS_GRID_STEP: f32 = 5.0;
const MASS_LAYERS: usize = 64;
const MASS_TREES_PER_LAYER: usize = 300;
const MASS_BUSHES_PER_LAYER: usize = 300;
const MASS_JITTER: f32 = 1.0;

/// Stylized Klamtii conifer card set (`assets/conifer_klamtii/`).
///
/// Four 512x512 alpha-cutout cells packed in the left 1024x1024 quadrant of the
/// atlas as a 2x2 grid. The baked cells come from the permissively licensed
/// Klamtii Tree Sprite package (see `LICENSE.txt` and `bake_klamtii.py`):
/// - cell 0: `tree_a0001.png` graded green full fir
/// - cell 1: `tree_a0002.png` graded green full fir
/// - cell 2: `tree_b0001.png` graded green slim spruce
/// - cell 3: `tree_a0003.png` gold regrade (the derived gold variant)
///
/// Tree `i` gets base variant `i % 4`, so ~25% of trees are gold. Near trees
/// emit two cards sharing the exact tree centre: card 0 is a camera-facing
/// Y-billboard and card 1 is a fixed 90-degree crossed plane using the same
/// variant (so both baked trunks coincide at the shared centre). Far trees
/// collapse card 1 to a single 2-tri camera-facing billboard. Quality scales
/// layer density and draw distance.
const CONIFER_VARIANT_SIZE: usize = 512;
const CONIFER_ATLAS_LEAF_SIZE: usize = 1024;
const CONIFER_ATLAS_W: usize = 2048;
const CONIFER_ATLAS_H: usize = 1024;
const CONIFER_ATLAS_LEFT: &[u8] =
    include_bytes!("../assets/conifer_klamtii/conifer_atlas_left.rgba");
/// Conifer card geometry (6.4 x 8.5 m, bottom on the ground).
const CONIFER_CARD_W: f32 = 6.4;
const CONIFER_CARD_H: f32 = 8.5;
/// Klamtii source/baked trunks are horizontally centred at u ~= 241/512
/// (image centre is 0.5). The shader shifts each card along its horizontal
/// axis by `(0.5 - 241/512) * cardWidth` so the painted trunk/cross axis runs
/// through the shared tree centre instead of the image centre.
#[cfg(test)]
const CONIFER_TRUNK_U: f32 = 241.0 / 512.0;
/// Gentle conifer canopy sway scale (reduced from the demo's 0.4 so trunks
/// stay planted and distant cards do not visibly slide).
const CONIFER_WIND_SPEED: f32 = 0.16;
/// Fraction of the conifer card height sunk below the terrain hit so the baked
/// Klamtii root flare is mostly hidden by the track surface.
const CONIFER_ROOT_SINK_FRACTION: f32 = 0.09;
/// Minimum horizontal spacing between mass trees so trunks cannot coincide.
const MASS_TREE_SPACING_SQ: f32 = 4.6 * 4.6;

/// Per-quality conifer density and draw-distance scaling. Low-end quality
/// reduces density and draw distance while remaining card-based; it never
/// falls back to faceted low-poly tree geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConiferQuality {
    Low,
    Medium,
    High,
}

impl ConiferQuality {
    /// Distance (m) at which a near crossed-card tree switches to the far
    /// single-billboard tier (card 1 dissolves across the hysteresis band and
    /// collapses at/after this distance).
    pub const fn far_enter(self) -> f32 {
        match self {
            Self::Low => 28.0,
            Self::Medium => 42.0,
            Self::High => 55.0,
        }
    }

    /// Distance (m) at/below which a far single-billboard tree returns to the
    /// near crossed-card tier. Kept below `far_enter` for hysteresis.
    pub const fn far_exit(self) -> f32 {
        match self {
            Self::Low => 22.0,
            Self::Medium => 34.0,
            Self::High => 45.0,
        }
    }

    /// Mass-foliage draw/cull distance. The shader fades conifer visibility
    /// by IGN dither over the final 38% of this distance (start at 62%).
    pub const fn max_distance(self) -> f32 {
        match self {
            Self::Low => 98.0,
            Self::Medium => 135.0,
            Self::High => 175.0,
        }
    }

    /// Scale the requested tree-mass layers for low-end density reduction.
    pub const fn scale_layers(self, layers: u32) -> u32 {
        match self {
            Self::High => layers,
            Self::Medium => (layers * 3).div_ceil(4),
            Self::Low => layers.div_ceil(2),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// Hysteresis selector for the conifer near/far tier. A tree becomes far at
/// `far_enter` and only returns to near crossed cards at or below `far_exit`.
pub fn conifer_far_for_distance(
    currently_far: bool,
    distance: f32,
    quality: ConiferQuality,
) -> bool {
    if currently_far {
        distance > quality.far_exit()
    } else {
        distance >= quality.far_enter()
    }
}

/// Visible fraction of card 1 across the far-tier hysteresis band: 1 at/below
/// `far_exit`, 0 at/above `far_enter`. Mirrors the WGSL formula for tests so
/// card 1 dissolves via alpha-test dither before collapsing.
#[cfg(test)]
pub fn conifer_card1_visibility(distance: f32, quality: ConiferQuality) -> f32 {
    let span = (quality.far_enter() - quality.far_exit()).max(0.001);
    ((quality.far_enter() - distance) / span).clamp(0.0, 1.0)
}

/// Near-field foliage meshes still sample the leaf half of the atlas, so they
/// keep the original brighter palette and look unchanged by the conifer spike.
const TREE_GREENS: [[f32; 3]; 5] = [
    [0.42, 0.62, 0.22],
    [0.34, 0.58, 0.18],
    [0.50, 0.66, 0.24],
    [0.30, 0.52, 0.20],
    [0.58, 0.68, 0.28],
];

/// The legacy broadleaf mass-tree palette. Present on `dev` as `TREE_TINTS`;
/// it is identical to the near-field `TREE_GREENS` values, so the A/B keeps
/// the old broadleaf colours exactly.
const LEGACY_TREE_TINTS: [[f32; 3]; 5] = TREE_GREENS;

const BUSH_TINTS: [[f32; 3]; 4] = [
    [0.28, 0.48, 0.16],
    [0.36, 0.55, 0.18],
    [0.24, 0.42, 0.14],
    [0.44, 0.58, 0.22],
];

pub struct BuiltVegetation {
    pub texture: SceneTexture,
    pub meshes: Vec<MeshData>,
    pub tiers: [Vec<usize>; 3],
    pub trees: usize,
    pub bushes: usize,
    pub candidates: usize,
    pub collision_candidates: usize,
    pub visual_candidates: usize,
    pub near_candidates: usize,
    pub mid_candidates: usize,
    pub far_candidates: usize,
    pub min_candidate_distance: f32,
    pub sample_candidate: [f32; 3],
    pub mass: MassFoliage,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MassFoliageInstance {
    pub center: [f32; 4],
    pub shape: [f32; 4],
    pub tint: [f32; 4],
    pub cluster: [f32; 4],
}

/// One authored conifer tree decoded from the synthetic `tree_placements`
/// track visual mesh (ADR-0035).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreePlacement {
    pub position: [f32; 3],
    pub yaw: f32,
    pub width: f32,
    pub height: f32,
    pub variant: usize,
}

pub struct MassFoliage {
    /// Exact conifer billboards (kind 0), the default style.
    pub tree_instances: Vec<MassFoliageInstance>,
    /// Legacy broadleaf mass trees (kind 3 foliage, kind 1 trunks).
    pub legacy_tree_instances: Vec<MassFoliageInstance>,
    pub bush_instances: Vec<MassFoliageInstance>,
    pub tree_layer_ends: Vec<u32>,
    pub legacy_tree_layer_ends: Vec<u32>,
    pub bush_layer_ends: Vec<u32>,
    pub texture: usize,
    /// Number of authored trees baked directly from `tree_placements` (0 for
    /// procedural mass foliage). Authored trees occupy one always-enabled
    /// layer and are not density-scaled by the tree-mass slider.
    pub authored_trees: usize,
}

#[derive(Default)]
struct MeshBuilder {
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    fn push_mesh(&self, name: &str, texture: Option<usize>, foliage: bool) -> MeshData {
        MeshData {
            name: name.to_string(),
            vertices: self.vertices.clone(),
            indices: self.indices.clone(),
            model: glam::Mat4::IDENTITY,
            texture,
            grass_texture: None,
            outline: None,
            alpha: 1.0,
            emissive: [0.0; 3],
            casts_static_shadow: !foliage,
            casts_dynamic_shadow: false,
            is_decal: false,
            foliage,
            billboard: false,
            racing_line: false,
            track_blend: None,
            terrain_blend: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn card(
        &mut self,
        center: Vec3,
        width: f32,
        height: f32,
        yaw: f32,
        tilt: f32,
        cluster_center: Vec3,
        tint: [f32; 3],
        phase: f32,
        wind_weight: f32,
    ) {
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let up = (Vec3::Y * tilt.cos() + Vec3::new(yaw.sin(), 0.0, yaw.cos()) * tilt.sin())
            .normalize_or(Vec3::Y);
        let half_w = width * 0.5;
        let half_h = height * 0.5;
        let base = self.vertices.len() as u32;
        // The foliage atlas packs the conifer silhouette in its left half and
        // the legacy leaf pattern in its right half. Near-field foliage meshes
        // use the leaf half so their look is unchanged by the conifer spike.
        const ATLAS_LEAF_U0: f32 = 0.5;
        let corners = [
            (
                center - right * half_w - up * half_h,
                [ATLAS_LEAF_U0, 0.0],
                0.0,
            ),
            (center + right * half_w - up * half_h, [1.0, 0.0], 0.0),
            (center + right * half_w + up * half_h, [1.0, 1.0], 1.0),
            (
                center - right * half_w + up * half_h,
                [ATLAS_LEAF_U0, 1.0],
                1.0,
            ),
        ];
        for (position, uv, top) in corners {
            let normal = (position - cluster_center + Vec3::Y * 0.28).normalize_or(Vec3::Y);
            let shade = 0.76 + top * 0.24;
            self.vertices.push(MeshVertex {
                position: position.to_array(),
                normal: normal.to_array(),
                color: [tint[0] * shade, tint[1] * shade, tint[2] * shade],
                uv,
                wind: [wind_weight * (0.45 + top * 0.55), phase],
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn trunk(
        &mut self,
        base: Vec3,
        height: f32,
        radius: f32,
        lean: Vec3,
        phase: f32,
        tint: [f32; 3],
    ) {
        const SIDES: usize = 6;
        const RINGS: usize = 3;
        let first = self.vertices.len() as u32;
        for ring in 0..=RINGS {
            let t = ring as f32 / RINGS as f32;
            let center = base + lean * t + Vec3::Y * (height * t);
            let ring_radius = radius * (1.0 - 0.58 * t);
            for side in 0..SIDES {
                let angle = side as f32 / SIDES as f32 * TAU;
                let normal = Vec3::new(angle.cos(), 0.0, angle.sin());
                let position = center + normal * ring_radius;
                let shade = 0.72 + 0.28 * t;
                self.vertices.push(MeshVertex {
                    position: position.to_array(),
                    normal: normal.to_array(),
                    color: [
                        tint[0] * 0.22 * shade,
                        tint[1] * 0.20 * shade,
                        tint[2] * 0.16 * shade,
                    ],
                    uv: [0.0, 0.0],
                    wind: [0.0, phase],
                });
            }
        }
        for ring in 0..RINGS {
            let start = first + (ring * SIDES) as u32;
            let next = start + SIDES as u32;
            for side in 0..SIDES as u32 {
                let a = start + side;
                let b = start + (side + 1) % SIDES as u32;
                let c = next + side;
                let d = next + (side + 1) % SIDES as u32;
                self.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }
}

#[derive(Default)]
struct GroupBuilder {
    foliage: MeshBuilder,
    trunks: MeshBuilder,
}

pub fn build(
    visual: &TrackVisual,
    metadata: &TrackMetadata,
    collision: &TrackCollision,
    seed: u64,
) -> BuiltVegetation {
    let texture = foliage_atlas();
    let collider = TrackCollider::from_collision(collision, metadata);
    let grass_surfaces = metadata
        .surfaces
        .iter()
        .filter(|surface| surface.name.to_ascii_uppercase().contains("GRASS"))
        .map(|surface| surface.id)
        .collect::<Vec<_>>();
    let spawn = metadata
        .spawns
        .first()
        .map(|spawn| Vec3::from_array(spawn.position))
        .unwrap_or(Vec3::ZERO);

    let mut groups = (0..3).map(|_| GroupBuilder::default()).collect::<Vec<_>>();
    let mut tree_points: Vec<Vec3> = Vec::new();
    let mut bush_points: Vec<Vec3> = Vec::new();
    let mut trees = 0usize;
    let mut bushes = 0usize;
    let mut rng = Lcg::new(seed as u32);
    let road = RoadMask::from_visual(visual);
    let mut candidates = grid_grass_candidates(&collider, &grass_surfaces, spawn, &road);
    let collision_candidate_count = candidates.len();
    let require_grass_surface = !candidates.is_empty();
    let visual_candidates = if candidates.is_empty() {
        visual_grass_candidates(visual, spawn, &mut rng)
    } else {
        Vec::new()
    };
    let visual_candidate_count = visual_candidates.len();
    candidates.extend(visual_candidates);
    for index in (1..candidates.len()).rev() {
        let swap = rng.next_index(index + 1);
        candidates.swap(index, swap);
    }

    let candidate_count = candidates.len();
    let sample_candidate = candidates
        .first()
        .map(|candidate| candidate.to_array())
        .unwrap_or([0.0; 3]);
    let mut near_candidates = 0usize;
    let mut mid_candidates = 0usize;
    let mut far_candidates = 0usize;
    let mut min_candidate_distance = f32::INFINITY;
    for candidate in &candidates {
        let distance = ((candidate.x - spawn.x).powi(2) + (candidate.z - spawn.z).powi(2)).sqrt();
        min_candidate_distance = min_candidate_distance.min(distance);
        if distance < 30.0 {
            near_candidates += 1;
        } else if distance < 52.0 {
            mid_candidates += 1;
        } else {
            far_candidates += 1;
        }
    }
    let mass_candidates = candidates.clone();
    let mut tree_groups = [0usize; 3];
    let mut bush_groups = [0usize; 3];
    for candidate in candidates {
        let Some(hit) = collider.raycast(
            Vec3::new(candidate.x, candidate.y + 80.0, candidate.z),
            Vec3::NEG_Y,
            200.0,
        ) else {
            continue;
        };
        if hit.normal.y < 0.6
            || road.near(hit.point, 1.0)
            || (require_grass_surface && !grass_surfaces.contains(&hit.surface))
        {
            continue;
        }
        let distance = ((hit.point.x - spawn.x).powi(2) + (hit.point.z - spawn.z).powi(2)).sqrt();
        if distance < 7.0 {
            continue;
        }
        let group = if distance < 30.0 {
            0
        } else if distance < 52.0 {
            1
        } else {
            2
        };
        let roll = rng.next_f32();
        if roll < 0.16
            && tree_groups[group] < TREE_GROUP_CAPS[group]
            && tree_points
                .iter()
                .all(|point| point.distance_squared(hit.point) > TREE_SPACING_SQ)
        {
            tree_points.push(hit.point);
            trees += 1;
            tree_groups[group] += 1;
            add_tree(&mut groups[group], hit.point, &mut rng);
            if trees >= MAX_TREES && bushes >= MAX_BUSHES {
                break;
            }
            continue;
        }
        if roll < 0.34
            && bush_groups[group] < BUSH_GROUP_CAPS[group]
            && bush_points
                .iter()
                .all(|point| point.distance_squared(hit.point) > BUSH_SPACING_SQ)
        {
            bush_points.push(hit.point);
            bushes += 1;
            bush_groups[group] += 1;
            add_bush(&mut groups[group], hit.point, &mut rng);
            if trees >= MAX_TREES && bushes >= MAX_BUSHES {
                break;
            }
        }
    }

    let mass = build_mass(
        &mass_candidates,
        &road,
        &collider,
        &grass_surfaces,
        require_grass_surface,
        &mut rng,
    );
    let mut meshes = Vec::new();
    let mut tiers = [Vec::new(), Vec::new(), Vec::new()];
    for (tier, group) in groups.into_iter().enumerate() {
        if !group.foliage.vertices.is_empty() {
            tiers[tier].push(meshes.len());
            meshes.push(
                group
                    .foliage
                    .push_mesh(&format!("style-foliage-{tier}"), Some(0), true),
            );
        }
        if !group.trunks.vertices.is_empty() {
            tiers[tier].push(meshes.len());
            meshes.push(
                group
                    .trunks
                    .push_mesh(&format!("style-trunks-{tier}"), None, false),
            );
        }
    }

    BuiltVegetation {
        texture,
        meshes,
        tiers,
        trees,
        bushes,
        candidates: candidate_count,
        collision_candidates: collision_candidate_count,
        visual_candidates: visual_candidate_count,
        near_candidates,
        mid_candidates,
        far_candidates,
        min_candidate_distance,
        sample_candidate,
        mass,
    }
}

fn build_mass(
    candidates: &[Vec3],
    road: &RoadMask,
    collider: &TrackCollider,
    grass_surfaces: &[u16],
    require_grass_surface: bool,
    rng: &mut Lcg,
) -> MassFoliage {
    let mut tree_instances = Vec::with_capacity(MASS_LAYERS * MASS_TREES_PER_LAYER * 2);
    let mut legacy_tree_instances = Vec::with_capacity(MASS_LAYERS * MASS_TREES_PER_LAYER * 14);
    let mut bush_instances = Vec::with_capacity(MASS_LAYERS * MASS_BUSHES_PER_LAYER * 5);
    let mut tree_layer_ends = Vec::with_capacity(MASS_LAYERS);
    let mut legacy_tree_layer_ends = Vec::with_capacity(MASS_LAYERS);
    let mut bush_layer_ends = Vec::with_capacity(MASS_LAYERS);
    let mut tree_index = 0usize;
    // Tree candidates are consumed without replacement across and within
    // layers, with jittered hits checked against a minimum horizontal spacing.
    let mut available_tree_candidates: Vec<usize> = (0..candidates.len()).collect();
    let mut placed_tree_points: Vec<Vec3> = Vec::new();
    if !candidates.is_empty() {
        for _ in 0..MASS_LAYERS {
            if !available_tree_candidates.is_empty() {
                let start_cards = tree_instances.len();
                let mut layer_trees = 0usize;
                while layer_trees < MASS_TREES_PER_LAYER && !available_tree_candidates.is_empty() {
                    let pick = rng.next_index(available_tree_candidates.len());
                    let candidate_index = available_tree_candidates.swap_remove(pick);
                    let candidate = candidates[candidate_index];
                    let point = jitter_point(candidate, rng);
                    let Some(hit) = collider.raycast(
                        Vec3::new(point.x, point.y + 80.0, point.z),
                        Vec3::NEG_Y,
                        200.0,
                    ) else {
                        continue;
                    };
                    if hit.normal.y < 0.6
                        || road.near(hit.point, 1.0)
                        || (require_grass_surface && !grass_surfaces.contains(&hit.surface))
                    {
                        continue;
                    }
                    if placed_tree_points.iter().any(|placed| {
                        let dx = placed.x - hit.point.x;
                        let dz = placed.z - hit.point.z;
                        dx * dx + dz * dz < MASS_TREE_SPACING_SQ
                    }) {
                        continue;
                    }
                    // Snapshot the RNG before the conifer emitter consumes the
                    // shared per-tree draw sequence. The legacy emitter replays
                    // exactly the old broadleaf sequence from that snapshot, so
                    // both styles describe the same accepted tree points.
                    let legacy_rng = *rng;
                    add_mass_tree(&mut tree_instances, hit.point, tree_index % 4, rng);
                    let mut legacy_rng = legacy_rng;
                    add_mass_legacy_tree(&mut legacy_tree_instances, hit.point, &mut legacy_rng);
                    placed_tree_points.push(hit.point);
                    tree_index += 1;
                    layer_trees += 1;
                }
                // Only count layers that actually placed trees; remaining
                // layers are omitted so maxLayers honestly reflects the
                // available unique spaced tree pool.
                if tree_instances.len() > start_cards {
                    tree_layer_ends.push(tree_instances.len() as u32);
                    legacy_tree_layer_ends.push(legacy_tree_instances.len() as u32);
                }
            }
            for _ in 0..MASS_BUSHES_PER_LAYER {
                let candidate = candidates[rng.next_index(candidates.len())];
                let point = jitter_point(candidate, rng);
                let Some(hit) = collider.raycast(
                    Vec3::new(point.x, point.y + 80.0, point.z),
                    Vec3::NEG_Y,
                    200.0,
                ) else {
                    continue;
                };
                if hit.normal.y < 0.6
                    || road.near(hit.point, 1.0)
                    || (require_grass_surface && !grass_surfaces.contains(&hit.surface))
                {
                    continue;
                }
                add_mass_bush(&mut bush_instances, hit.point, rng);
            }
            bush_layer_ends.push(bush_instances.len() as u32);
        }
    }
    MassFoliage {
        tree_instances,
        legacy_tree_instances,
        bush_instances,
        tree_layer_ends,
        legacy_tree_layer_ends,
        bush_layer_ends,
        texture: 0,
        authored_trees: 0,
    }
}

/// Decode the synthetic `tree_placements` mesh appended by track-pack.
///
/// Each encoded tree is three duplicate vertices forming one degenerate
/// triangle: position = tree base, normal = `[width_m, height_m, variant]`,
/// uv = `[yaw_rad, 0]`. Invalid/non-finite placements or non-positive sizes and
/// variants outside `0..=3` are ignored defensively.
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn parse_tree_placements(visual: &TrackVisual) -> Vec<TreePlacement> {
    let mut placements = Vec::new();
    for (mesh, buffers) in visual.meshes.iter().zip(visual.mesh_buffers.iter()) {
        if mesh.name != "tree_placements" {
            continue;
        }
        for triangle in buffers.indices.chunks_exact(3) {
            let index = triangle[0] as usize;
            let Some(position) = buffers.positions.get(index) else {
                continue;
            };
            let Some(normal) = buffers.normals.get(index) else {
                continue;
            };
            let Some(uv) = buffers.uvs.get(index) else {
                continue;
            };
            let (width, height, variant) = (normal[0], normal[1], normal[2]);
            if !position.iter().all(|value| value.is_finite())
                || !uv[0].is_finite()
                || !width.is_finite()
                || !height.is_finite()
                || !variant.is_finite()
                || width <= 0.0
                || height <= 0.0
                || !(0.0..=3.0).contains(&variant)
            {
                continue;
            }
            placements.push(TreePlacement {
                position: *position,
                yaw: uv[0],
                width,
                height,
                variant: variant.round() as usize,
            });
        }
    }
    placements
}

/// Build the conifer card mass for authored `tree_placements`.
///
/// Every authored tree emits the same two cards as a procedural conifer tree
/// (card 0 at the authored tree yaw, card 1 fixed at +90 degrees) sharing the
/// exact centre, width, height, variant, root sink and planted wind. All
/// authored trees live in one layer so they render by default and are not
/// hidden or density-scaled by the tree-mass slider/default.
pub fn build_authored_mass(placements: &[TreePlacement]) -> MassFoliage {
    let mut tree_instances = Vec::with_capacity(placements.len() * 2);
    for placement in placements {
        add_authored_tree(&mut tree_instances, placement);
    }
    let tree_layer_ends = if tree_instances.is_empty() {
        Vec::new()
    } else {
        vec![tree_instances.len() as u32]
    };
    MassFoliage {
        tree_instances,
        legacy_tree_instances: Vec::new(),
        bush_instances: Vec::new(),
        tree_layer_ends,
        legacy_tree_layer_ends: Vec::new(),
        bush_layer_ends: Vec::new(),
        texture: 0,
        authored_trees: placements.len(),
    }
}

fn add_authored_tree(instances: &mut Vec<MassFoliageInstance>, placement: &TreePlacement) {
    let base = Vec3::from_array(placement.position);
    let sink = placement.height * CONIFER_ROOT_SINK_FRACTION;
    let center = base + Vec3::Y * (placement.height * 0.5 - sink);
    for (index, card_yaw) in [placement.yaw, placement.yaw + FRAC_PI_2]
        .into_iter()
        .enumerate()
    {
        push_mass_card(
            instances,
            center,
            placement.width,
            placement.height,
            card_yaw,
            0.0,
            center,
            [placement.yaw, index as f32, 0.0],
            placement.variant as f32,
            CONIFER_WIND_SPEED,
            0.0,
        );
    }
}

fn jitter_point(point: Vec3, rng: &mut Lcg) -> Vec3 {
    Vec3::new(
        point.x + (rng.next_f32() - 0.5) * MASS_JITTER * 2.0,
        point.y,
        point.z + (rng.next_f32() - 0.5) * MASS_JITTER * 2.0,
    )
}

#[allow(clippy::too_many_arguments)]
fn push_mass_card(
    instances: &mut Vec<MassFoliageInstance>,
    center: Vec3,
    width: f32,
    height: f32,
    yaw: f32,
    tilt: f32,
    cluster_center: Vec3,
    tint: [f32; 3],
    phase: f32,
    wind_weight: f32,
    kind: f32,
) {
    instances.push(MassFoliageInstance {
        center: [center.x, center.y, center.z, kind],
        shape: [width, height, yaw, tilt],
        tint: [tint[0], tint[1], tint[2], phase],
        cluster: [
            cluster_center.x,
            cluster_center.y,
            cluster_center.z,
            wind_weight,
        ],
    });
}

/// Near conifer tree: two alpha-cutout cards sharing one exact centre axis.
/// Card 0 is a camera-facing Y-billboard (in the shader) and card 1 is a fixed
/// perpendicular plane at `phase + 90 degrees`; both use the same variant so
/// their baked trunks overlap into one trunk at the shared vertical axis. Both
/// cards are sunk by `CONIFER_ROOT_SINK_FRACTION` of card height so the root
/// flare is hidden below terrain. Far trees collapse card 1 in the shader.
fn add_mass_tree(
    instances: &mut Vec<MassFoliageInstance>,
    base: Vec3,
    variant: usize,
    rng: &mut Lcg,
) {
    // Consume exactly the old per-tree draw sequence so shared-RNG placement
    // and legacy A/B shape variation stay aligned.
    let height = 2.6 + rng.next_f32() * 1.9;
    let radius = 1.0 + rng.next_f32() * 0.9;
    let height_norm = (height - 2.6) / 1.9;
    let radius_norm = (radius - 1.0) / 0.9;
    let scale_x = 0.5 + radius_norm * 0.7;
    let scale_y = 0.5 + height_norm * 0.7;
    let _legacy_tone = rng.next_index(5);
    let phase = rng.next_f32() * TAU;
    let _lean = Vec3::new(
        (rng.next_f32() - 0.5) * 0.55,
        0.0,
        (rng.next_f32() - 0.5) * 0.55,
    );
    burn_legacy_tree_draws(rng);

    let card_w = CONIFER_CARD_W * scale_x;
    let card_h = CONIFER_CARD_H * scale_y;
    let sink = card_h * CONIFER_ROOT_SINK_FRACTION;
    let center = base + Vec3::Y * (card_h * 0.5 - sink);
    for (index, card_yaw) in [phase, phase + FRAC_PI_2].into_iter().enumerate() {
        push_mass_card(
            instances,
            center,
            card_w,
            card_h,
            card_yaw,
            0.0,
            center,
            // tint_phase: r = shared tree yaw (sway frame / cross axis),
            // g = card index (0 billboard, 1 fixed crossed plane),
            // b = CPU far-tier flag (0 near, 1 far), w = shared atlas variant.
            [phase, index as f32, 0.0],
            variant as f32,
            CONIFER_WIND_SPEED,
            0.0,
        );
    }
}

/// Consume exactly the random draws that the old broadleaf tree construction
/// used. This is intentionally a no-op: it keeps downstream placement and
/// per-layer instance counts identical while the visible geometry changes.
fn burn_legacy_tree_draws(rng: &mut Lcg) {
    let cluster_count = 2 + (rng.next_f32() * 2.0) as usize;
    for cluster in 0..cluster_count {
        if cluster != 0 {
            rng.next_f32();
            rng.next_f32();
            rng.next_f32();
        }
        rng.next_f32(); // cluster radius
        let cards = 4 + (rng.next_f32() * 3.0) as usize;
        for _ in 0..cards {
            for _ in 0..8 {
                rng.next_f32();
            }
        }
    }
}

/// The old broadleaf mass-tree emitter, restored verbatim from `dev` except
/// for the shader-routing kinds: foliage cards use kind 3 and trunk cards kind
/// 1, so the shared mass shader sends both through the legacy leaf path. The
/// geometry, `LEGACY_TREE_TINTS` table, per-card wind weight, and trunk cards
/// are the old implementation.
fn add_mass_legacy_tree(instances: &mut Vec<MassFoliageInstance>, base: Vec3, rng: &mut Lcg) {
    let height = 2.6 + rng.next_f32() * 1.9;
    let radius = 1.0 + rng.next_f32() * 0.9;
    let tint = LEGACY_TREE_TINTS[rng.next_index(LEGACY_TREE_TINTS.len())];
    let phase = rng.next_f32() * TAU;
    let lean = Vec3::new(
        (rng.next_f32() - 0.5) * 0.55,
        0.0,
        (rng.next_f32() - 0.5) * 0.55,
    );
    let trunk_tint = [0.12, 0.075, 0.04];
    for index in 0..2 {
        push_mass_card(
            instances,
            base + lean * 0.5 + Vec3::Y * (height * 0.5),
            0.22,
            height,
            phase + index as f32 * FRAC_PI_2,
            0.0,
            base,
            trunk_tint,
            phase,
            0.0,
            1.0,
        );
    }

    let cluster_count = 2 + (rng.next_f32() * 2.0) as usize;
    for cluster in 0..cluster_count {
        let offset = if cluster == 0 {
            Vec3::ZERO
        } else {
            Vec3::new(
                (rng.next_f32() - 0.5) * radius * 1.8,
                (rng.next_f32() - 0.35) * height * 0.26,
                (rng.next_f32() - 0.5) * radius * 1.8,
            )
        };
        let cluster_center = base + lean + Vec3::Y * (height * 0.84) + offset;
        let cluster_radius = radius * (0.85 + rng.next_f32() * 0.35);
        let cards = 4 + (rng.next_f32() * 3.0) as usize;
        for card in 0..cards {
            let yaw = rng.next_f32() * TAU + card as f32 * TAU / cards as f32;
            let tilt = (rng.next_f32() - 0.5) * 0.75;
            let size = cluster_radius * (0.82 + rng.next_f32() * 0.45);
            let center = cluster_center
                + Vec3::new(
                    (rng.next_f32() - 0.5) * cluster_radius * 0.8,
                    (rng.next_f32() - 0.5) * cluster_radius * 0.55,
                    (rng.next_f32() - 0.5) * cluster_radius * 0.8,
                );
            let jitter = 0.82 + rng.next_f32() * 0.36;
            push_mass_card(
                instances,
                center,
                size * 1.12,
                size,
                yaw,
                tilt,
                cluster_center,
                [tint[0] * jitter, tint[1] * jitter, tint[2] * jitter],
                phase + rng.next_f32() * 0.7,
                0.92,
                3.0,
            );
        }
    }
}

fn add_mass_bush(instances: &mut Vec<MassFoliageInstance>, base: Vec3, rng: &mut Lcg) {
    let center = base + Vec3::Y * (0.42 + rng.next_f32() * 0.32);
    let radius = 0.72 + rng.next_f32() * 0.7;
    let tint = BUSH_TINTS[rng.next_index(BUSH_TINTS.len())];
    let phase = rng.next_f32() * TAU;
    let cards = 4 + (rng.next_f32() * 2.0) as usize;
    for card in 0..cards {
        let yaw = rng.next_f32() * TAU + card as f32 * TAU / cards as f32;
        let tilt = (rng.next_f32() - 0.5) * 0.55;
        let size = radius * (0.82 + rng.next_f32() * 0.42);
        let jitter = 0.86 + rng.next_f32() * 0.28;
        push_mass_card(
            instances,
            center,
            size * 1.12,
            size,
            yaw,
            tilt,
            center,
            [tint[0] * jitter, tint[1] * jitter, tint[2] * jitter],
            phase + rng.next_f32() * 0.5,
            0.78,
            2.0,
        );
    }
}

struct RoadMask {
    cell: f32,
    cells: HashMap<(i32, i32), Vec<[Vec3; 3]>>,
    large: Vec<[Vec3; 3]>,
}

impl RoadMask {
    #[allow(clippy::chunks_exact_to_as_chunks)]
    fn from_visual(visual: &TrackVisual) -> Self {
        let cell = 16.0;
        let mut cells: HashMap<(i32, i32), Vec<[Vec3; 3]>> = HashMap::new();
        let mut large = Vec::new();
        for (mesh, buffers) in visual.meshes.iter().zip(visual.mesh_buffers.iter()) {
            let material = visual.materials.get(mesh.material as usize);
            let label = format!(
                "{} {}",
                mesh.name,
                material
                    .map(|material| material.name.as_str())
                    .unwrap_or("")
            )
            .to_ascii_lowercase();
            let is_road = !label.contains("grass")
                && (label.contains("asphalt")
                    || label.contains("asp")
                    || label.contains("tarmac")
                    || label.contains("drift track")
                    || label.contains("track")
                    || label.contains("kerb")
                    || label.contains("road")
                    || label.contains("anello")
                    || label.contains("aspo")
                    || label.contains("pista")
                    || label.contains("circuit")
                    || label.contains("runway")
                    || label.contains("concrete"));
            if !is_road {
                continue;
            }
            for triangle in buffers.indices.chunks_exact(3) {
                let Some(a) = buffers
                    .positions
                    .get(triangle[0] as usize)
                    .map(|position| Vec3::from_array(*position))
                else {
                    continue;
                };
                let Some(b) = buffers
                    .positions
                    .get(triangle[1] as usize)
                    .map(|position| Vec3::from_array(*position))
                else {
                    continue;
                };
                let Some(c) = buffers
                    .positions
                    .get(triangle[2] as usize)
                    .map(|position| Vec3::from_array(*position))
                else {
                    continue;
                };
                let min_x = a.x.min(b.x).min(c.x);
                let max_x = a.x.max(b.x).max(c.x);
                let min_z = a.z.min(b.z).min(c.z);
                let max_z = a.z.max(b.z).max(c.z);
                let min_cell_x = (min_x / cell).floor() as i32;
                let max_cell_x = (max_x / cell).floor() as i32;
                let min_cell_z = (min_z / cell).floor() as i32;
                let max_cell_z = (max_z / cell).floor() as i32;
                if (max_cell_x - min_cell_x + 1) * (max_cell_z - min_cell_z + 1) > 256 {
                    large.push([a, b, c]);
                    continue;
                }
                for cell_z in min_cell_z..=max_cell_z {
                    for cell_x in min_cell_x..=max_cell_x {
                        cells.entry((cell_x, cell_z)).or_default().push([a, b, c]);
                    }
                }
            }
        }
        Self { cell, cells, large }
    }

    fn near(&self, point: Vec3, radius: f32) -> bool {
        let reach = (radius / self.cell).ceil() as i32;
        let center_x = (point.x / self.cell).floor() as i32;
        let center_z = (point.z / self.cell).floor() as i32;
        let radius_sq = radius * radius;
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let Some(triangles) = self.cells.get(&(center_x + dx, center_z + dz)) else {
                    continue;
                };
                for triangle in triangles {
                    if point_triangle_distance_sq_xz(point, triangle) <= radius_sq {
                        return true;
                    }
                }
            }
        }
        self.large
            .iter()
            .any(|triangle| point_triangle_distance_sq_xz(point, triangle) <= radius_sq)
    }
}

fn point_triangle_distance_sq_xz(point: Vec3, triangle: &[Vec3; 3]) -> f32 {
    let p = Vec2::new(point.x, point.z);
    let a = Vec2::new(triangle[0].x, triangle[0].z);
    let b = Vec2::new(triangle[1].x, triangle[1].z);
    let c = Vec2::new(triangle[2].x, triangle[2].z);
    let ab = b - a;
    let bc = c - b;
    let ca = a - c;
    let ap = p - a;
    let bp = p - b;
    let cp = p - c;
    let d1 = cross2(ab, ap);
    let d2 = cross2(bc, bp);
    let d3 = cross2(ca, cp);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    if !(has_neg && has_pos) {
        return 0.0;
    }
    segment_distance_sq(p, a, b)
        .min(segment_distance_sq(p, b, c))
        .min(segment_distance_sq(p, c, a))
}

fn segment_distance_sq(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let length_sq = ab.length_squared();
    if length_sq <= 1e-8 {
        return (point - a).length_squared();
    }
    let t = ((point - a).dot(ab) / length_sq).clamp(0.0, 1.0);
    (point - (a + ab * t)).length_squared()
}

fn cross2(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

fn grid_grass_candidates(
    collider: &TrackCollider,
    grass_surfaces: &[u16],
    spawn: Vec3,
    road: &RoadMask,
) -> Vec<Vec3> {
    let step = GRASS_GRID_STEP;
    let half = TRACK_RADIUS;
    let steps = (half / step).ceil() as i32;
    let mut candidates = Vec::new();
    for dz in -steps..=steps {
        for dx in -steps..=steps {
            let x = spawn.x + dx as f32 * step;
            let z = spawn.z + dz as f32 * step;
            if (x - spawn.x).powi(2) + (z - spawn.z).powi(2) > half * half {
                continue;
            }
            let Some(hit) = collider.raycast(Vec3::new(x, 500.0, z), Vec3::NEG_Y, 1000.0) else {
                continue;
            };
            if grass_surfaces.contains(&hit.surface) && road.near(hit.point, MAX_VERGE_DISTANCE) {
                candidates.push(hit.point);
            }
        }
    }
    candidates
}

#[allow(clippy::chunks_exact_to_as_chunks)]
fn visual_grass_candidates(visual: &TrackVisual, spawn: Vec3, rng: &mut Lcg) -> Vec<Vec3> {
    let mut candidates = Vec::new();
    for (mesh, buffers) in visual.meshes.iter().zip(visual.mesh_buffers.iter()) {
        let material = visual.materials.get(mesh.material as usize);
        let label = format!(
            "{} {}",
            mesh.name,
            material
                .map(|material| material.name.as_str())
                .unwrap_or("")
        )
        .to_ascii_lowercase();
        if !label.contains("grass") || label.contains("0grassext") || buffers.indices.len() < 3 {
            continue;
        }
        let mut triangles = 0usize;
        for triangle in buffers.indices.chunks_exact(3) {
            let Some(a) = buffers
                .positions
                .get(triangle[0] as usize)
                .map(|position| Vec3::from_array(*position))
            else {
                continue;
            };
            let Some(b) = buffers
                .positions
                .get(triangle[1] as usize)
                .map(|position| Vec3::from_array(*position))
            else {
                continue;
            };
            let Some(c) = buffers
                .positions
                .get(triangle[2] as usize)
                .map(|position| Vec3::from_array(*position))
            else {
                continue;
            };
            for _ in 0..12 {
                let mut u = rng.next_f32();
                let mut v = rng.next_f32();
                if u + v > 1.0 {
                    u = 1.0 - u;
                    v = 1.0 - v;
                }
                let point = a + (b - a) * u + (c - a) * v;
                let distance = ((point.x - spawn.x).powi(2) + (point.z - spawn.z).powi(2)).sqrt();
                if distance <= TRACK_RADIUS {
                    candidates.push(point);
                }
            }
            triangles += 1;
            if triangles >= 5000 || candidates.len() >= 12_000 {
                break;
            }
        }
        if candidates.len() >= 12_000 {
            break;
        }
    }
    for index in (1..candidates.len()).rev() {
        let swap = rng.next_index(index + 1);
        candidates.swap(index, swap);
    }
    candidates
}

fn add_tree(builder: &mut GroupBuilder, base: Vec3, rng: &mut Lcg) {
    let height = 2.6 + rng.next_f32() * 1.9;
    let radius = 1.0 + rng.next_f32() * 0.9;
    let lean = Vec3::new(
        (rng.next_f32() - 0.5) * 0.55,
        0.0,
        (rng.next_f32() - 0.5) * 0.55,
    );
    let tint = TREE_GREENS[rng.next_index(TREE_GREENS.len())];
    let phase = rng.next_f32() * TAU;

    builder.trunks.trunk(
        base,
        height,
        0.10 + rng.next_f32() * 0.07,
        lean,
        phase,
        tint,
    );

    let cluster_count = 2 + (rng.next_f32() * 2.0) as usize;
    for cluster in 0..cluster_count {
        let offset = if cluster == 0 {
            Vec3::ZERO
        } else {
            Vec3::new(
                (rng.next_f32() - 0.5) * radius * 1.8,
                (rng.next_f32() - 0.35) * height * 0.26,
                (rng.next_f32() - 0.5) * radius * 1.8,
            )
        };
        let cluster_center = base + lean + Vec3::Y * (height * 0.84) + offset;
        let cluster_radius = radius * (0.85 + rng.next_f32() * 0.35);
        let cards = 4 + (rng.next_f32() * 3.0) as usize;
        for card in 0..cards {
            let yaw = rng.next_f32() * TAU + card as f32 * TAU / cards as f32;
            let tilt = (rng.next_f32() - 0.5) * 0.75;
            let size = cluster_radius * (0.82 + rng.next_f32() * 0.45);
            let center = cluster_center
                + Vec3::new(
                    (rng.next_f32() - 0.5) * cluster_radius * 0.8,
                    (rng.next_f32() - 0.5) * cluster_radius * 0.55,
                    (rng.next_f32() - 0.5) * cluster_radius * 0.8,
                );
            let jitter = 0.82 + rng.next_f32() * 0.36;
            builder.foliage.card(
                center,
                size * 1.12,
                size,
                yaw,
                tilt,
                cluster_center,
                [tint[0] * jitter, tint[1] * jitter, tint[2] * jitter],
                phase + rng.next_f32() * 0.7,
                0.92,
            );
        }
    }
}

fn add_bush(builder: &mut GroupBuilder, base: Vec3, rng: &mut Lcg) {
    let center = base + Vec3::Y * (0.42 + rng.next_f32() * 0.32);
    let radius = 0.72 + rng.next_f32() * 0.7;
    let tint = BUSH_TINTS[rng.next_index(BUSH_TINTS.len())];
    let phase = rng.next_f32() * TAU;
    let cards = 4 + (rng.next_f32() * 2.0) as usize;
    for card in 0..cards {
        let yaw = rng.next_f32() * TAU + card as f32 * TAU / cards as f32;
        let tilt = (rng.next_f32() - 0.5) * 0.55;
        let size = radius * (0.82 + rng.next_f32() * 0.42);
        let jitter = 0.86 + rng.next_f32() * 0.28;
        builder.foliage.card(
            center,
            size * 1.12,
            size,
            yaw,
            tilt,
            center,
            [tint[0] * jitter, tint[1] * jitter, tint[2] * jitter],
            phase + rng.next_f32() * 0.5,
            0.78,
        );
    }
}

/// One atlas sampled by every vegetation draw:
/// - left 1024x1024: four conifer variants in a 2x2 grid (512x512 each)
/// - right 1024x1024: legacy leaf pattern (near-field cards and mass bushes)
///
/// Cell row 0 is the card bottom; mass quads map `uv.y = 0` to the bottom.
pub(crate) fn foliage_atlas() -> SceneTexture {
    let width = CONIFER_ATLAS_W;
    let height = CONIFER_ATLAS_H;
    let mut rgba = vec![0u8; width * height * 4];

    // Left 1024x1024 quadrant: four pre-baked, stylized Klamtii cells in a
    // 2x2 grid (cell row 0 is the tree base). See bake_klamtii.py.
    assert_eq!(
        CONIFER_ATLAS_LEFT.len(),
        CONIFER_ATLAS_LEAF_SIZE * CONIFER_ATLAS_LEAF_SIZE * 4
    );
    let left_row_bytes = CONIFER_ATLAS_LEAF_SIZE * 4;
    for row in 0..CONIFER_ATLAS_LEAF_SIZE {
        let src = row * left_row_bytes;
        let dst = row * width * 4;
        rgba[dst..dst + left_row_bytes]
            .copy_from_slice(&CONIFER_ATLAS_LEFT[src..src + left_row_bytes]);
    }

    let leaf = leaf_texture();
    let leaf_w = leaf.width as usize;
    let leaf_h = leaf.height as usize;
    for y in 0..CONIFER_ATLAS_LEAF_SIZE {
        for x in 0..CONIFER_ATLAS_LEAF_SIZE {
            let sx = (x as f32 + 0.5) * leaf_w as f32 / CONIFER_ATLAS_LEAF_SIZE as f32 - 0.5;
            let sy = (y as f32 + 0.5) * leaf_h as f32 / CONIFER_ATLAS_LEAF_SIZE as f32 - 0.5;
            let texel = bilinear_rgba(&leaf.rgba8, leaf_w, leaf_h, sx, sy);
            let index = (y * width + CONIFER_VARIANT_SIZE * 2 + x) * 4;
            rgba[index..index + 4].copy_from_slice(&texel);
        }
    }

    SceneTexture {
        width: width as u32,
        height: height as u32,
        rgba8: rgba,
        srgb: true,
    }
}

fn bilinear_rgba(rgba8: &[u8], width: usize, height: usize, x: f32, y: f32) -> [u8; 4] {
    let x0 = x.floor().clamp(0.0, (width - 1) as f32) as usize;
    let y0 = y.floor().clamp(0.0, (height - 1) as f32) as usize;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = (x - x0 as f32).clamp(0.0, 1.0);
    let fy = (y - y0 as f32).clamp(0.0, 1.0);
    let mut out = [0u8; 4];
    for (channel, slot) in out.iter_mut().enumerate() {
        let p00 = rgba8[(y0 * width + x0) * 4 + channel] as f32;
        let p10 = rgba8[(y0 * width + x1) * 4 + channel] as f32;
        let p01 = rgba8[(y1 * width + x0) * 4 + channel] as f32;
        let p11 = rgba8[(y1 * width + x1) * 4 + channel] as f32;
        let top = p00 + (p10 - p00) * fx;
        let bottom = p01 + (p11 - p01) * fx;
        *slot = (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn leaf_texture() -> SceneTexture {
    const SIZE: usize = 128;
    let mut rng = Lcg::new(0x51f1_5eed);
    let mut leaves = Vec::new();
    for _ in 0..30 {
        let angle = rng.next_f32() * TAU;
        let radius = 0.16 + rng.next_f32() * 0.64;
        let cx = radius * angle.cos();
        let cy = radius * angle.sin() * 0.92;
        let length = 0.13 + rng.next_f32() * 0.20;
        let width = length * (0.30 + rng.next_f32() * 0.18);
        let rotation = angle + (rng.next_f32() - 0.5) * 1.4;
        leaves.push((cx, cy, length, width, rotation, rng.next_f32()));
    }
    for _ in 0..10 {
        let angle = rng.next_f32() * TAU;
        let radius = rng.next_f32() * 0.32;
        let cx = radius * angle.cos();
        let cy = radius * angle.sin();
        let length = 0.10 + rng.next_f32() * 0.13;
        let width = length * (0.34 + rng.next_f32() * 0.16);
        let rotation = angle + (rng.next_f32() - 0.5) * 1.8;
        leaves.push((cx, cy, length, width, rotation, rng.next_f32()));
    }

    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let v = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let mut coverage = 0.0f32;
            let mut leaf_shade = 0.5f32;
            let mut vein = 0.0f32;
            for (cx, cy, length, width, rotation, variation) in &leaves {
                let cos = rotation.cos();
                let sin = rotation.sin();
                let dx = u - cx;
                let dy = v - cy;
                let rotated_x = dx * cos + dy * sin;
                let rotated_y = -dx * sin + dy * cos;
                let distance = ((rotated_x / length).powi(2) + (rotated_y / width).powi(2)).sqrt();
                let edge = ((1.0 - distance) / 0.14).clamp(0.0, 1.0);
                let leaf_coverage = edge * edge * (3.0 - 2.0 * edge);
                if leaf_coverage > coverage {
                    coverage = leaf_coverage;
                    leaf_shade = *variation;
                    vein = if rotated_y.abs() < width * 0.16 {
                        1.0
                    } else {
                        0.0
                    };
                }
            }
            if coverage <= 0.0 {
                continue;
            }
            let noise = hash2(x as f32 * 0.27, y as f32 * 0.27);
            let height_shade = 0.56 + (0.5 - v * 0.5) * 0.30;
            let shade = (height_shade + leaf_shade * 0.22 + (noise - 0.5) * 0.12 - vein * 0.16)
                .clamp(0.20, 1.0);
            let index = (y * SIZE + x) * 4;
            rgba[index] = (34.0 + shade * 58.0) as u8;
            rgba[index + 1] = (82.0 + shade * 84.0) as u8;
            rgba[index + 2] = (24.0 + shade * 28.0) as u8;
            rgba[index + 3] = (coverage * 255.0 + 0.5) as u8;
        }
    }
    SceneTexture {
        width: SIZE as u32,
        height: SIZE as u32,
        rgba8: rgba,
        srgb: true,
    }
}

fn hash2(x: f32, y: f32) -> f32 {
    let mut value = x.sin() * 43758.547 + y.cos() * 22578.145;
    value = (value - value.floor()).abs();
    value
}

#[derive(Clone, Copy)]
struct Lcg(u32);

impl Lcg {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    fn next_index(&mut self, len: usize) -> usize {
        ((self.next_f32() * len as f32) as usize).min(len.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn foliage_atlas_has_expected_layout() {
        let atlas = foliage_atlas();
        assert_eq!(atlas.width, 2048);
        assert_eq!(atlas.height, 1024);
        assert_eq!(atlas.rgba8.len(), 2048 * 1024 * 4);
    }

    fn cell_image(atlas: &SceneTexture, variant: usize) -> Vec<u8> {
        let width = atlas.width as usize;
        let cell_x = (variant % 2) * CONIFER_VARIANT_SIZE;
        let cell_y = (variant / 2) * CONIFER_VARIANT_SIZE;
        let mut out = Vec::with_capacity(CONIFER_VARIANT_SIZE * CONIFER_VARIANT_SIZE * 4);
        for row in 0..CONIFER_VARIANT_SIZE {
            let src = ((cell_y + row) * width + cell_x) * 4;
            out.extend_from_slice(&atlas.rgba8[src..src + CONIFER_VARIANT_SIZE * 4]);
        }
        out
    }

    fn cell_mean_rgb(cell: &[u8]) -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        let mut count = 0.0f32;
        for pixel in cell.as_chunks::<4>().0 {
            if pixel[3] >= 200 {
                for channel in 0..3 {
                    sum[channel] += pixel[channel] as f32;
                }
                count += 1.0;
            }
        }
        [sum[0] / count, sum[1] / count, sum[2] / count]
    }

    #[test]
    fn conifer_silhouette_is_opaque_centre_and_empty_corner() {
        let atlas = foliage_atlas();
        let width = atlas.width as usize;
        // Variant 0 occupies atlas x 0..512. Its centreline maps to atlas
        // column 256; row 0 is the card bottom, so row 100 is low on the tree.
        let opaque = atlas.rgba8[(100 * width + 256) * 4 + 3];
        let corner = atlas.rgba8[(5 * width + 5) * 4 + 3];
        let corner_rgb = &atlas.rgba8[(5 * width + 5) * 4..(5 * width + 5) * 4 + 3];
        assert!(opaque > 200, "expected opaque bough, got {opaque}");
        assert!(corner < 20, "expected empty corner, got {corner}");
        assert!(
            corner_rgb.iter().map(|value| *value as u32).sum::<u32>() > 30,
            "transparent texels should be colour-bled, not black: {corner_rgb:?}"
        );
    }

    #[test]
    fn foliage_atlas_is_deterministic() {
        assert_eq!(foliage_atlas().rgba8, foliage_atlas().rgba8);
    }

    #[test]
    fn klamtii_atlas_has_three_green_cells_and_derived_gold() {
        let atlas = foliage_atlas();
        assert_eq!(CONIFER_ATLAS_LEFT.len(), 1024 * 1024 * 4);
        for variant in 0..3 {
            let mean = cell_mean_rgb(&cell_image(&atlas, variant));
            assert!(
                mean[1] > mean[0] && mean[1] > mean[2],
                "cell {variant} should be green, got {mean:?}"
            );
            assert!(
                mean[1] > 60.0,
                "cell {variant} should be lifted out of crushed CGI shadows: {mean:?}"
            );
        }
        let gold = cell_mean_rgb(&cell_image(&atlas, 3));
        assert!(
            gold[0] > gold[1] && gold[1] > gold[2],
            "gold cell should be warm yellow/amber, got {gold:?}"
        );
        assert!(
            gold[0] > 120.0,
            "gold cell should read visibly gold, got {gold:?}"
        );
    }

    #[test]
    fn klamtii_cells_are_distinct_and_baked_once() {
        let atlas = foliage_atlas();
        let cells = (0..4)
            .map(|variant| cell_image(&atlas, variant))
            .collect::<Vec<_>>();
        for first in 0..4 {
            for second in (first + 1)..4 {
                assert_ne!(
                    cells[first], cells[second],
                    "cells {first} and {second} match"
                );
            }
        }
        // The left quadrant is copied verbatim from the baked asset, so
        // regenerating the atlas yields identical cell bytes.
        let rebuilt = foliage_atlas();
        assert_eq!(cell_image(&atlas, 1), cell_image(&rebuilt, 1));
    }

    #[test]
    fn klamtii_cells_have_clean_cutout_alpha() {
        // Regression for dark alpha fringes: every transparent cell texel has
        // non-black colour bleed, while the corner alpha remains cut out.
        let atlas = foliage_atlas();
        for variant in 0..4 {
            let cell = cell_image(&atlas, variant);
            let corner = &cell[0..4];
            assert_eq!(corner[3], 0, "cell {variant} corner alpha should be 0");
            assert!(
                corner[0] as u32 + corner[1] as u32 + corner[2] as u32 > 30,
                "cell {variant} corner should not be black"
            );
            let opaque = cell
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[3] > 200)
                .count();
            assert!(
                opaque > 20_000,
                "cell {variant} should keep the conifer silhouette: {opaque} opaque texels"
            );
        }
    }

    #[test]
    fn conifer_tree_emits_two_cards_sharing_centre_and_variant() {
        let mut instances = Vec::new();
        let mut rng = Lcg::new(7);
        add_mass_tree(&mut instances, Vec3::new(1.0, 2.0, 3.0), 2, &mut rng);
        assert_eq!(instances.len(), 2);
        let tree_yaw = instances[0].tint[0];
        let card0 = &instances[0];
        let card1 = &instances[1];
        // Exact shared centre, width, height and variant (one trunk at the
        // shared vertical centre axis).
        assert_eq!(card0.center, card1.center);
        assert_eq!(card0.shape[0], card1.shape[0]);
        assert_eq!(card0.shape[1], card1.shape[1]);
        assert_eq!(card0.tint[0], card1.tint[0]);
        assert_eq!(card0.tint[0], tree_yaw);
        assert_eq!(card0.tint[3], 2.0);
        assert_eq!(card1.tint[3], 2.0);
        // Near pair: card 0 fixed at tree base yaw; card 1 fixed at +90 deg.
        assert_eq!(card0.shape[2], tree_yaw);
        let expected_cross = tree_yaw + FRAC_PI_2;
        let diff = (card1.shape[2] - expected_cross).rem_euclid(TAU);
        assert!(diff < 1e-4 || (TAU - diff) < 1e-4);
        for (index, card) in instances.iter().enumerate() {
            assert_eq!(card.center[3], 0.0);
            assert_eq!(card.tint[1], index as f32);
            assert_eq!(card.tint[2], 0.0);
            assert_eq!(card.shape[3], 0.0);
            assert!(card.shape[0] >= CONIFER_CARD_W * 0.5);
            assert!(card.shape[0] <= CONIFER_CARD_W * 1.2 + 1e-4);
            assert!(card.shape[1] >= CONIFER_CARD_H * 0.5);
            assert!(card.shape[1] <= CONIFER_CARD_H * 1.2 + 1e-4);
            assert_eq!(card.cluster[3], CONIFER_WIND_SPEED);
        }
        const {
            assert!(CONIFER_WIND_SPEED <= 0.18, "conifer sway should be gentle");
        }
        // Variant assignment is direct i % 4 (gold for variant 3), same on both.
        let mut gold = Vec::new();
        let mut gold_rng = Lcg::new(7);
        add_mass_tree(&mut gold, Vec3::ZERO, 3, &mut gold_rng);
        assert_eq!(gold.len(), 2);
        assert_eq!(gold[0].tint[3], 3.0);
        assert_eq!(gold[1].tint[3], 3.0);
    }

    #[test]
    fn conifer_tree_yaw_varies_per_tree() {
        let mut instances = Vec::new();
        let mut rng = Lcg::new(21);
        add_mass_tree(&mut instances, Vec3::ZERO, 0, &mut rng);
        let tree_yaw = instances[0].tint[0];
        assert_eq!(instances[0].tint[0], instances[1].tint[0]);
        assert_eq!(instances[0].shape[2], tree_yaw);
        let mut other = Vec::new();
        add_mass_tree(&mut other, Vec3::ZERO, 0, &mut rng);
        assert_ne!(other[0].tint[0], tree_yaw);
    }

    #[test]
    fn near_cross_is_a_fixed_world_yaw_perpendicular_pair() {
        // Both near cards are fixed world-yaw planes: card 0 at tree_yaw and
        // card 1 exactly +90 degrees, independent of any camera. Far card 0
        // orientation is decided in the shader from the CPU hysteresis flag.
        let mut rng = Lcg::new(0x77);
        for _ in 0..12 {
            let mut instances = Vec::new();
            add_mass_tree(&mut instances, Vec3::ZERO, 0, &mut rng);
            let yaw0 = instances[0].shape[2];
            let yaw1 = instances[1].shape[2];
            let diff = (yaw1 - yaw0).rem_euclid(TAU);
            assert!((diff - FRAC_PI_2).abs() < 1e-4);
            assert_eq!(instances[0].tint[0], yaw0);
            assert_eq!(instances[1].tint[0], yaw0);
        }
    }

    #[test]
    fn conifer_cards_are_sunk_to_hide_the_root_flare() {
        let mut instances = Vec::new();
        let mut rng = Lcg::new(11);
        let base = Vec3::new(-4.0, 1.5, 8.0);
        add_mass_tree(&mut instances, base, 0, &mut rng);
        assert_eq!(instances.len(), 2);
        assert_eq!(instances[0].center, instances[1].center);
        for card in &instances {
            let bottom = card.center[1] - card.shape[1] * 0.5;
            let expected = base.y - card.shape[1] * CONIFER_ROOT_SINK_FRACTION;
            assert!((bottom - expected).abs() < 1e-4);
            assert!(bottom < base.y, "root flare should sit below terrain");
        }
        const {
            assert!(CONIFER_ROOT_SINK_FRACTION >= 0.08 && CONIFER_ROOT_SINK_FRACTION <= 0.10);
        }
        assert!((CONIFER_CARD_H * CONIFER_ROOT_SINK_FRACTION - 0.765).abs() < 0.01);
    }

    #[test]
    fn conifer_variant_assignment_preserves_quarter_gold() {
        let mut gold_trees = 0;
        for index in 0..64 {
            let mut instances = Vec::new();
            let mut rng = Lcg::new(3 + index as u32);
            let base = index % 4;
            add_mass_tree(&mut instances, Vec3::ZERO, base, &mut rng);
            assert_eq!(instances.len(), 2);
            assert_eq!(instances[0].tint[3], base as f32);
            assert_eq!(instances[1].tint[3], base as f32);
            if base == 3 {
                gold_trees += 1;
            }
        }
        assert_eq!(gold_trees, 16, "expected ~25% gold trees");
    }

    #[test]
    fn conifer_quality_hysteresis_dissolve_and_density_scaling() {
        for quality in [
            ConiferQuality::Low,
            ConiferQuality::Medium,
            ConiferQuality::High,
        ] {
            assert!(quality.max_distance() > 0.0);
            assert!(quality.far_enter() > quality.far_exit());
            assert!(!conifer_far_for_distance(false, 0.0, quality));
            assert!(conifer_far_for_distance(
                false,
                quality.far_enter(),
                quality
            ));
            let midpoint = (quality.far_enter() + quality.far_exit()) * 0.5;
            assert!(conifer_far_for_distance(true, midpoint, quality));
            assert!(!conifer_far_for_distance(false, midpoint, quality));
            assert!(!conifer_far_for_distance(true, quality.far_exit(), quality));
            assert!(conifer_far_for_distance(
                true,
                quality.far_exit() + 0.01,
                quality
            ));
            assert_eq!(conifer_card1_visibility(0.0, quality), 1.0);
            assert_eq!(conifer_card1_visibility(quality.far_exit(), quality), 1.0);
            assert_eq!(conifer_card1_visibility(quality.far_enter(), quality), 0.0);
            assert!((conifer_card1_visibility(midpoint, quality) - 0.5).abs() < 1e-5);
        }
        assert_eq!(ConiferQuality::Low.far_enter(), 28.0);
        assert_eq!(ConiferQuality::Medium.far_enter(), 42.0);
        assert_eq!(ConiferQuality::High.far_enter(), 55.0);
        assert_eq!(ConiferQuality::Low.far_exit(), 22.0);
        assert_eq!(ConiferQuality::Medium.far_exit(), 34.0);
        assert_eq!(ConiferQuality::High.far_exit(), 45.0);
        assert!(ConiferQuality::Low.max_distance() < ConiferQuality::Medium.max_distance());
        assert!(ConiferQuality::Medium.max_distance() < ConiferQuality::High.max_distance());
        assert_eq!(ConiferQuality::Low.max_distance(), 98.0);
        assert_eq!(ConiferQuality::Medium.max_distance(), 135.0);
        assert_eq!(ConiferQuality::High.max_distance(), 175.0);
        for layers in [0, 1, 2, 4, 12, 64] {
            let high = ConiferQuality::High.scale_layers(layers);
            let medium = ConiferQuality::Medium.scale_layers(layers);
            let low = ConiferQuality::Low.scale_layers(layers);
            assert!(low <= medium && medium <= high);
        }
        assert!(ConiferQuality::Medium.scale_layers(12) < 12);
        assert!(ConiferQuality::Low.scale_layers(12) < ConiferQuality::Medium.scale_layers(12));
    }

    #[test]
    fn baked_klamtii_trunk_axis_is_off_image_centre() {
        // Trunk flare rows sit near the bottom of the card (raw cell row 0 is
        // the base). Collect brown wood texels per cell and verify the median
        // horizontal axis is at ~241/512 (image centre would be 256/512).
        let mut axes = Vec::new();
        for cell in 0..4usize {
            let cell_x = (cell % 2) * CONIFER_VARIANT_SIZE;
            let cell_y = (cell / 2) * CONIFER_VARIANT_SIZE;
            let mut xs = Vec::new();
            for row in 35..80usize {
                let y = cell_y + row;
                for x in 0..CONIFER_VARIANT_SIZE {
                    let index = (y * CONIFER_ATLAS_LEAF_SIZE + cell_x + x) * 4;
                    let pixel = &CONIFER_ATLAS_LEFT[index..index + 4];
                    let (red, green) = (pixel[0] as f32, pixel[1] as f32);
                    if pixel[3] >= 200 && red >= green * 0.98 && red > 30.0 {
                        xs.push(x);
                    }
                }
            }
            assert!(!xs.is_empty(), "cell {cell} should contain trunk texels");
            xs.sort_unstable();
            let median = xs[xs.len() / 2] as f32;
            assert!(
                (238.0..=244.0).contains(&median),
                "cell {cell} trunk median {median} should be near 241/512"
            );
            axes.push(median);
        }
        let mean = axes.iter().sum::<f32>() / axes.len() as f32;
        assert!(
            (mean - CONIFER_TRUNK_U * CONIFER_VARIANT_SIZE as f32).abs() <= 2.0,
            "trunk axis mean {mean} should match CONIFER_TRUNK_U offset constant"
        );
        const {
            assert!(CONIFER_TRUNK_U < 0.5, "trunk axis is left of image centre");
        }
    }

    #[test]
    fn legacy_tree_replays_conifer_rng_and_emits_more_cards() {
        let base = Vec3::new(1.0, 0.5, -2.0);
        let mut conifer_rng = Lcg::new(99);
        let mut legacy_rng = conifer_rng;
        let mut conifer = Vec::new();
        let mut legacy = Vec::new();
        add_mass_tree(&mut conifer, base, 1, &mut conifer_rng);
        add_mass_legacy_tree(&mut legacy, base, &mut legacy_rng);
        // The legacy emitter replays exactly the old per-tree draw sequence, so
        // both emitters consume the same RNG draws from a shared snapshot.
        assert_eq!(conifer_rng.0, legacy_rng.0);
        assert_eq!(conifer.len(), 2);
        assert!(
            legacy.len() > conifer.len(),
            "legacy broadleaf should emit trunk + cluster cards: {} vs {}",
            legacy.len(),
            conifer.len()
        );
        // First two are trunk cards (kind 1), then legacy foliage (kind 3).
        assert_eq!(legacy[0].center[3], 1.0);
        assert_eq!(legacy[1].center[3], 1.0);
        assert_eq!(legacy[2].center[3], 3.0);
    }

    fn synthetic_tree_placements_visual() -> TrackVisual {
        use sim_types::{Aabb, MeshBuffers, MeshRef};
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut colors = Vec::new();
        let mut indices = Vec::new();
        let trees = [
            ([10.0, 2.0, -5.0], 0.5, 3.0, 7.5, 2.0),
            ([-3.0, 0.0, 8.0], -1.25, 2.5, 6.0, 3.0),
            // Invalid entries: ignored defensively.
            ([0.0, 0.0, 0.0], 0.0, 0.0, 5.0, 0.0),
            ([0.0, 0.0, 0.0], 0.0, 2.0, -1.0, 0.0),
            ([0.0, 0.0, 0.0], 0.0, 2.0, 5.0, 4.0),
            ([f32::NAN, 0.0, 0.0], 0.0, 2.0, 5.0, 0.0),
        ];
        for (position, yaw, width, height, variant) in trees {
            let base = positions.len() as u32;
            for _ in 0..3 {
                positions.push(position);
                normals.push([width, height, variant]);
                uvs.push([yaw, 0.0]);
                colors.push([1.0, 1.0, 1.0]);
            }
            indices.extend([base, base + 1, base + 2]);
        }
        TrackVisual {
            meshes: vec![MeshRef {
                name: "tree_placements".to_string(),
                vertex_offset: 0,
                vertex_count: positions.len() as u32,
                index_offset: 0,
                index_count: indices.len() as u32,
                material: 0,
                bounds: Aabb {
                    min: [-3.0, 0.0, -5.0],
                    max: [10.0, 2.0, 8.0],
                },
                lod: 0,
            }],
            materials: Vec::new(),
            textures: Vec::new(),
            mesh_buffers: vec![MeshBuffers {
                positions,
                normals,
                uvs,
                colors,
                indices,
            }],
            instances: Vec::new(),
        }
    }

    #[test]
    fn parse_tree_placements_reads_synthetic_mesh_and_ignores_invalid() {
        let placements = parse_tree_placements(&synthetic_tree_placements_visual());
        assert_eq!(placements.len(), 2);
        assert_eq!(
            placements[0],
            TreePlacement {
                position: [10.0, 2.0, -5.0],
                yaw: 0.5,
                width: 3.0,
                height: 7.5,
                variant: 2,
            }
        );
        assert_eq!(
            placements[1],
            TreePlacement {
                position: [-3.0, 0.0, 8.0],
                yaw: -1.25,
                width: 2.5,
                height: 6.0,
                variant: 3,
            }
        );
        let empty = TrackVisual {
            meshes: Vec::new(),
            materials: Vec::new(),
            textures: Vec::new(),
            mesh_buffers: Vec::new(),
            instances: Vec::new(),
        };
        assert!(parse_tree_placements(&empty).is_empty());
    }

    #[test]
    fn authored_mass_builds_two_sunk_cards_per_tree_in_one_layer() {
        let placements = parse_tree_placements(&synthetic_tree_placements_visual());
        let mass = build_authored_mass(&placements);
        assert_eq!(mass.authored_trees, 2);
        assert_eq!(mass.tree_instances.len(), 4);
        assert_eq!(mass.tree_layer_ends, vec![4]);
        assert!(mass.legacy_tree_instances.is_empty());
        assert!(mass.legacy_tree_layer_ends.is_empty());
        assert!(mass.bush_instances.is_empty());
        for (tree_index, placement) in placements.iter().enumerate() {
            let card0 = &mass.tree_instances[tree_index * 2];
            let card1 = &mass.tree_instances[tree_index * 2 + 1];
            let expected_center = Vec3::from_array(placement.position)
                + Vec3::Y
                    * (placement.height * 0.5 - placement.height * CONIFER_ROOT_SINK_FRACTION);
            for card in [card0, card1] {
                assert!((card.center[0] - expected_center.x).abs() < 1e-5);
                assert!((card.center[1] - expected_center.y).abs() < 1e-5);
                assert!((card.center[2] - expected_center.z).abs() < 1e-5);
                assert_eq!(card.center[3], 0.0);
                assert_eq!(card.shape[0], placement.width);
                assert_eq!(card.shape[1], placement.height);
                assert_eq!(card.tint[3], placement.variant as f32);
                assert_eq!(card.tint[2], 0.0, "far flags start false");
                assert_eq!(card.cluster[3], CONIFER_WIND_SPEED);
            }
            assert_eq!(card0.center, card1.center);
            assert_eq!(card0.shape[2], placement.yaw);
            assert_eq!(card1.shape[2], placement.yaw + FRAC_PI_2);
            assert_eq!(card0.tint[0], placement.yaw);
            assert_eq!(card1.tint[0], placement.yaw);
            assert_eq!(card0.tint[1], 0.0);
            assert_eq!(card1.tint[1], 1.0);
            let expected_bottom =
                placement.position[1] - placement.height * CONIFER_ROOT_SINK_FRACTION;
            assert!(
                (card0.center[1] - card0.shape[1] * 0.5 - expected_bottom).abs() < 1e-5,
                "authored root flare sits below the terrain hit"
            );
        }
    }

    #[test]
    fn conifer_and_legacy_mass_share_placement_and_tree_counts() {
        use sim_types::{Aabb, SurfaceSpec};

        let collision = TrackCollision {
            vertices: vec![
                [-500.0, 0.0, -500.0],
                [-500.0, 0.0, 500.0],
                [500.0, 0.0, 500.0],
                [500.0, 0.0, -500.0],
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            surface_ids: vec![1, 1],
            bounds: Aabb {
                min: [-500.0, 0.0, -500.0],
                max: [500.0, 0.0, 500.0],
            },
        };
        let metadata = TrackMetadata {
            name: "flat".to_string(),
            length: 100.0,
            spawns: Vec::new(),
            start_grid: Vec::new(),
            pit_boxes: Vec::new(),
            cameras: Vec::new(),
            sectors: Vec::new(),
            surfaces: vec![SurfaceSpec {
                id: 1,
                name: "GRASS".to_string(),
                friction: 1.0,
                roughness: 0.0,
            }],
        };
        let visual = TrackVisual {
            meshes: Vec::new(),
            materials: Vec::new(),
            textures: Vec::new(),
            mesh_buffers: Vec::new(),
            instances: Vec::new(),
        };
        let collider = TrackCollider::from_collision(&collision, &metadata);
        let road = RoadMask::from_visual(&visual);
        let candidates = (0..16)
            .map(|index| {
                Vec3::new(
                    (index % 4) as f32 * 18.0 - 27.0,
                    0.0,
                    (index / 4) as f32 * 18.0 - 27.0,
                )
            })
            .collect::<Vec<_>>();
        let mass = build_mass(
            &candidates,
            &road,
            &collider,
            &[1],
            true,
            &mut Lcg::new(0xAB),
        );

        // All 16 flat-grass candidates are unique and spaced 18 m apart, so
        // they fill one unique layer (16 trees x 2 cards = 32 instances) and
        // stop when exhausted; the legacy emitter shares the same accepted
        // points and emits more cards.
        assert_eq!(mass.tree_layer_ends.len(), 1);
        assert_eq!(mass.legacy_tree_layer_ends.len(), 1);
        assert_eq!(mass.tree_instances.len(), 32);
        assert_eq!(mass.tree_layer_ends[0], 32);
        assert_eq!(
            mass.legacy_tree_layer_ends.len(),
            mass.tree_layer_ends.len()
        );
        assert!(mass.legacy_tree_instances.len() > mass.tree_instances.len());
        let tree_centers = mass
            .tree_instances
            .as_chunks::<2>()
            .0
            .iter()
            .map(|cards| {
                assert_eq!(cards[0].center, cards[1].center);
                cards[0].center
            })
            .collect::<Vec<_>>();
        assert_eq!(tree_centers.len(), 16);
        for (i, first) in tree_centers.iter().enumerate() {
            for second in tree_centers.iter().skip(i + 1) {
                let dx = first[0] - second[0];
                let dz = first[2] - second[2];
                assert!(
                    dx * dx + dz * dz >= MASS_TREE_SPACING_SQ - 1e-3,
                    "mass trees must respect minimum spacing"
                );
            }
        }
    }
}
