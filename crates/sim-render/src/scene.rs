use std::collections::HashMap;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use serde_json::json;
use sim_types::{
    AssetManifest, CarVisual, MeshBuffers, MeshRef, NodeTransform, SteeringWheelCalibration,
    TextureRef, TrackCollision, TrackMetadata, TrackVisual,
};

use crate::camera::Camera;

const BACKGROUND_TERRAIN_COLOR: [f32; 3] = [0.12, 0.16, 0.22];

/// Default track blend mode: soft (smoothstep) at the dirt/grass edge.
pub const DEFAULT_TRACK_BLEND: f32 = 2.0;

/// Base opacity of the racing/rubbered line. Below 1.0 so it draws through the
/// transparent pipeline and reads as a tint on the asphalt rather than paint.
pub const RACING_LINE_ALPHA: f32 = 0.55;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub uv: [f32; 2],
    pub wind: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct OutlineVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct OutlineMesh {
    pub vertices: Vec<OutlineVertex>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct SceneTexture {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    /// Whether the texels are sRGB-encoded colour data. Masks and other raw
    /// data set this to false so they upload as linear `Rgba8Unorm`.
    pub srgb: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

pub struct MeshData {
    pub name: String,
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
    pub model: Mat4,
    pub texture: Option<usize>,
    pub grass_texture: Option<usize>,
    pub outline: Option<OutlineMesh>,
    pub alpha: f32,
    pub emissive: [f32; 3],
    pub casts_static_shadow: bool,
    pub casts_dynamic_shadow: bool,
    pub is_decal: bool,
    pub foliage: bool,
    pub billboard: bool,
    /// Racing/rubbered line ribbon: faded edges, lower opacity, no shadows.
    pub racing_line: bool,
    /// Runtime-only track material blend flag. Never serialized; `None` means
    /// the mesh does not use the tarmac/shoulder/grass blend.
    pub track_blend: Option<f32>,
    /// Runtime-only imported terrain splat blend. Both the dirt and grass
    /// meshes carry the same mask so either can sample both textures.
    pub terrain_blend: Option<TerrainBlend>,
}

#[derive(Debug, Clone, Copy)]
pub struct TerrainBlend {
    /// Texture sampled together with the mesh's base (dirt) texture.
    pub secondary_texture: usize,
    /// Linear world-space mask texture: 1 = grass, 0 = dirt.
    pub mask_texture: usize,
    /// World XZ origin of the mask.
    pub mask_min: [f32; 2],
    /// World-space length of one mask edge.
    pub mask_size: f32,
}

#[derive(Debug, Clone)]
pub struct SceneWheel {
    pub mesh_index: usize,
    pub base_model: Mat4,
    pub is_front: bool,
}

#[derive(Debug, Clone)]
pub struct RigWheel {
    pub mesh_index: usize,
    pub local_model: Mat4,
    pub is_front: bool,
    pub radius: f32,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CockpitNeedleSource {
    Speed,
    Rpm,
    Gear,
}

#[derive(Debug, Clone)]
pub struct CockpitNeedle {
    pub mesh_index: usize,
    pub center: Vec3,
    pub source: CockpitNeedleSource,
}

#[derive(Debug, Clone)]
pub struct CockpitCover {
    pub mesh_index: usize,
    pub source: CockpitNeedleSource,
}

#[derive(Debug, Clone)]
pub struct CockpitGearSegment {
    pub mesh_index: usize,
    pub center: Vec3,
    pub gear: i32,
}

/// Car-local placement of the shared cockpit steering wheel mesh.
///
/// `position` is in metres, `rotation_deg` is XYZ euler degrees applied
/// `Rz * Ry * Rx`, and `scale` is uniform. The wheel model's plane is local XY
/// with the column along +Z, so steering spins about local Z before placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteeringWheelPlacement {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: f32,
}

impl SteeringWheelPlacement {
    pub const IDENTITY: Self = Self {
        position: [0.0; 3],
        rotation_deg: [0.0; 3],
        scale: 1.0,
    };

    pub fn matrix(self) -> Mat4 {
        let [rx, ry, rz] = self.rotation_deg;
        let rotation = Quat::from_rotation_z(rz.to_radians())
            * Quat::from_rotation_y(ry.to_radians())
            * Quat::from_rotation_x(rx.to_radians());
        Mat4::from_scale_rotation_translation(
            Vec3::splat(self.scale),
            rotation,
            Vec3::from_array(self.position),
        )
    }

    pub fn from_calibration(calibration: &SteeringWheelCalibration) -> Self {
        Self {
            position: calibration.position,
            rotation_deg: calibration.rotation_deg,
            scale: calibration.scale,
        }
    }

    /// Decompose a baked `CarVisual.steering_wheel` fallback node transform.
    pub fn from_node_transform(node: &NodeTransform) -> Self {
        let rotation = Quat::from_xyzw(
            node.rotation_xyzw[0],
            node.rotation_xyzw[1],
            node.rotation_xyzw[2],
            node.rotation_xyzw[3],
        );
        let rotation = if rotation.length_squared() > 1e-8 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        let (z, y, x) = rotation.to_euler(glam::EulerRot::ZYX);
        let mut scale = Vec3::from_array(node.scale);
        if scale.x.abs() < 1e-8 || scale.y.abs() < 1e-8 || scale.z.abs() < 1e-8 {
            scale = Vec3::ONE;
        }
        Self {
            position: node.translation,
            rotation_deg: [x.to_degrees(), y.to_degrees(), z.to_degrees()],
            scale: scale.x,
        }
    }

    /// Explicit manifest calibration wins over the baked visual node fallback.
    pub fn from_sources(
        calibration: Option<&SteeringWheelCalibration>,
        node: Option<&NodeTransform>,
    ) -> Self {
        if let Some(calibration) = calibration {
            Self::from_calibration(calibration)
        } else if let Some(node) = node {
            Self::from_node_transform(node)
        } else {
            Self::IDENTITY
        }
    }
}

#[derive(Debug, Clone)]
pub struct CarRig {
    pub body_mesh_index: usize,
    pub body_local: Mat4,
    pub extra_body_meshes: Vec<usize>,
    /// `body_cabin` interior mesh indices; shown only in local cockpit/XR.
    pub cabin_meshes: Vec<usize>,
    pub glass_mesh_index: Option<usize>,
    pub brake_light_mesh_index: Option<usize>,
    pub reverse_light_mesh_index: Option<usize>,
    pub dashboard_mesh_index: Option<usize>,
    pub dashboard_local: Mat4,
    pub speedometer_face_mesh_index: Option<usize>,
    pub rpm_face_mesh_index: Option<usize>,
    pub cockpit_needles: Vec<CockpitNeedle>,
    pub cockpit_covers: Vec<CockpitCover>,
    pub gear_segments: Vec<CockpitGearSegment>,
    pub wheels: Vec<RigWheel>,
    pub steering_mesh_index: Option<usize>,
    pub steering_local: Mat4,
    pub steering_placement: SteeringWheelPlacement,
    pub decal_mesh_index: Option<usize>,
    pub decal_width: f32,
    pub decal_length: f32,
}

#[derive(Debug, Clone)]
pub struct GarageBay {
    pub wheels: Vec<SceneWheel>,
    pub camera: Camera,
    pub name: String,
    /// Catalog id for the bay. Loaded bays carry the car manifest id.
    pub car_id: String,
    /// `None` for configured bays whose car pack has not loaded yet.
    pub car: serde_json::Value,
    pub loaded: bool,
    pub color: [f32; 3],
    pub color_name: &'static str,
    /// Palette index for the bay paint.
    pub paint: usize,
    /// Whether the body accepts the data-driven paint at all. Textured factory
    /// liveries and bodies without enough red-ish paint vertices are false.
    pub recolorable: bool,
    /// Scene mesh index of the body, used when rewriting painted vertices.
    pub body_mesh_index: usize,
    /// Pre-recolour body buffers, retained only for vertex-recolorable bodies.
    pub original_body: Option<MeshBuffers>,
    /// Pre-recolour body texture, retained only for paint-capable textured
    /// bodies so paint changes can rebuild from the factory texels.
    pub original_body_texture: Option<SceneTexture>,
    pub decal_mesh_index: Option<usize>,
    pub decal_center: [f32; 3],
    pub decal_yaw: f32,
    pub decal_width: f32,
    pub decal_length: f32,
    pub decal_ground_y: f32,
}

#[derive(Debug, Clone, Default)]
pub struct VegetationGroups {
    pub near: Vec<usize>,
    pub mid: Vec<usize>,
    pub far: Vec<usize>,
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
}

pub struct Scene {
    pub meshes: Vec<MeshData>,
    pub textures: Vec<SceneTexture>,
    pub lines: Vec<LineVertex>,
    pub grass: crate::grass::GrassField,
    pub camera: Camera,
    pub debug_info: String,
    pub wheels: Vec<SceneWheel>,
    pub garage_bays: Vec<GarageBay>,
    pub car_mesh_range: Option<Range<usize>>,
    pub stats: SceneStats,
    pub car_rig: Option<CarRig>,
    pub car_rigs: Vec<CarRig>,
    pub vegetation: Option<VegetationGroups>,
    pub mass_foliage: Option<crate::vegetation::MassFoliage>,
    pub style_car_transform: Option<Mat4>,
    pub style_car_bounds: Option<sim_types::Aabb>,
}

#[derive(Debug, Clone, Copy)]
pub struct SceneStats {
    pub vertices: u32,
    pub triangles: u32,
    pub draw_calls: u32,
    pub textures: u32,
    pub collision_triangles: u32,
}

impl Scene {
    pub fn build(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
    ) -> Result<Scene, String> {
        Self::build_internal(visual, metadata, collision, manifest, false, false)
    }

    pub fn build_style_spike(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
    ) -> Result<Scene, String> {
        Self::build_internal(visual, metadata, collision, manifest, true, false)
    }

    pub fn build_style_spike_with_car(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
        car_visual: &CarVisual,
    ) -> Result<Scene, String> {
        let mut scene = Self::build_internal(visual, metadata, collision, manifest, true, false)?;
        let texture_base = scene.textures.len();
        for texture in &car_visual.textures {
            scene.textures.push(scene_texture(texture)?);
        }
        let base_transform = crate::garage::car_transform(metadata)?;
        let (_, rotation, _) = base_transform.to_scale_rotation_translation();
        let forward = rotation * Vec3::NEG_Z;
        let transform = Mat4::from_translation(forward * 24.0) * base_transform;
        let built = crate::garage::build_car(
            &mut scene,
            car_visual,
            texture_base,
            transform,
            [0.78, 0.08, 0.06],
            "style_car",
            false,
            true,
            false,
            false,
            None,
        )?;
        scene.style_car_transform = Some(transform);
        scene.style_car_bounds = Some(built.bounds);
        scene.car_rig = Some(built.rig.clone());
        scene.car_rigs.push(built.rig);
        scene.wheels = built.wheels;
        Ok(scene)
    }

    /// Production Drive scene with the Klamtii conifer card mass foliage and
    /// the track pack's own `prop_tree_*` visuals omitted. Car meshes are added
    /// afterwards by `Scene::build_garage_conifer`.
    pub(crate) fn build_drive_conifer(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
    ) -> Result<Scene, String> {
        Self::build_internal(visual, metadata, collision, manifest, false, true)
    }

    fn build_internal(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
        style_spike: bool,
        conifer_trees: bool,
    ) -> Result<Scene, String> {
        if visual.meshes.len() != visual.mesh_buffers.len() {
            return Err(format!(
                "track visual has {} mesh refs but {} mesh buffers",
                visual.meshes.len(),
                visual.mesh_buffers.len()
            ));
        }

        let authored_placements = if style_spike {
            Vec::new()
        } else {
            crate::vegetation::parse_tree_placements(visual)
        };
        let has_authored_trees = !authored_placements.is_empty();
        let omit_legacy_tree_meshes = conifer_trees || has_authored_trees;

        let mut textures = visual
            .textures
            .iter()
            .map(scene_texture)
            .collect::<Result<Vec<_>, _>>()?;
        let terrain_plan = imported_terrain_blend(visual);
        let terrain_mask_texture = terrain_plan.as_ref().map(|plan| {
            let index = textures.len();
            textures.push(build_terrain_mask(visual, plan));
            index
        });
        let mut meshes = Vec::with_capacity(visual.meshes.len());
        let mut stats = SceneStats {
            vertices: 0,
            triangles: 0,
            draw_calls: 0,
            textures: textures.len() as u32,
            collision_triangles: (collision.indices.len() / 3) as u32,
        };

        for (mesh_index, (mesh_ref, buffers)) in visual
            .meshes
            .iter()
            .zip(visual.mesh_buffers.iter())
            .enumerate()
        {
            if !style_spike && mesh_ref.name == "tree_placements" {
                continue;
            }
            if omit_legacy_tree_meshes
                && (mesh_ref.name.starts_with("prop_tree_")
                    || mesh_ref.name.starts_with("tree_cards"))
            {
                continue;
            }
            if buffers.positions.is_empty() || buffers.indices.is_empty() {
                continue;
            }
            let material = visual.materials.get(mesh_ref.material as usize);
            let color = material_color(visual, mesh_ref.material as usize);
            let is_background_terrain = mesh_ref.name.to_ascii_lowercase().contains("0grassext");
            let is_grass = !is_background_terrain
                && (mesh_ref.name.to_ascii_lowercase().contains("grass")
                    || material.is_some_and(|material| {
                        material.name.to_ascii_lowercase().contains("grass")
                    }));
            let is_tree_card = mesh_ref.name.starts_with("tree_cards");
            let is_racing_line = mesh_ref.name.to_ascii_lowercase().contains("racing_line")
                || material.is_some_and(|material| {
                    material.name.to_ascii_lowercase().contains("racing_line")
                });
            let track_blend = material
                .is_some_and(|material| material.name.to_ascii_lowercase().contains("dither"))
                .then_some(DEFAULT_TRACK_BLEND);
            let material_texture = material
                .and_then(|material| material.base_color_texture)
                .map(|index| index as usize);
            if let Some(index) = material_texture {
                if index >= textures.len() {
                    return Err(format!(
                        "mesh {} references missing texture {}",
                        mesh_ref.name, index
                    ));
                }
            }
            let terrain_member = terrain_plan
                .as_ref()
                .is_some_and(|plan| plan.contains(mesh_index));
            let (texture, grass_texture, terrain_blend) = if terrain_member {
                let plan = terrain_plan.as_ref().expect("terrain plan");
                (
                    Some(plan.dirt_texture),
                    None,
                    Some(TerrainBlend {
                        secondary_texture: plan.grass_texture,
                        mask_texture: terrain_mask_texture.expect("terrain mask texture"),
                        mask_min: plan.mask_min,
                        mask_size: plan.mask_size,
                    }),
                )
            } else {
                (
                    if is_grass { None } else { material_texture },
                    if is_grass { material_texture } else { None },
                    None,
                )
            };
            let outline = material.map(|material| material.outline).unwrap_or(false);
            let mut vertices = build_vertices(buffers, color);
            if is_background_terrain {
                for vertex in &mut vertices {
                    vertex.color = BACKGROUND_TERRAIN_COLOR;
                }
            } else if is_grass && !terrain_member {
                for vertex in &mut vertices {
                    vertex.color = crate::grass::GRASS_GROUND_COLOR;
                }
            } else if terrain_member {
                // The splat shader mixes the actual dirt/grass textures, so
                // keep the vertex colour neutral instead of tinting one side.
                for vertex in &mut vertices {
                    vertex.color = [1.0, 1.0, 1.0];
                }
            }
            for index in &buffers.indices {
                if *index as usize >= vertices.len() {
                    return Err(format!(
                        "mesh {} index {} is outside {} vertices",
                        mesh_ref.name,
                        index,
                        vertices.len()
                    ));
                }
            }
            stats.vertices += vertices.len() as u32;
            stats.triangles += (buffers.indices.len() / 3) as u32;
            stats.draw_calls += 1;
            meshes.push(MeshData {
                name: mesh_ref.name.clone(),
                vertices,
                indices: buffers.indices.clone(),
                model: Mat4::IDENTITY,
                texture,
                grass_texture,
                outline: if outline {
                    build_outline(buffers)
                } else {
                    None
                },
                alpha: if is_racing_line {
                    RACING_LINE_ALPHA
                } else {
                    material
                        .map(|material| material.base_color[3])
                        .unwrap_or(1.0)
                },
                emissive: [0.0; 3],
                casts_static_shadow: !is_racing_line,
                casts_dynamic_shadow: is_tree_card && !is_racing_line,
                is_decal: false,
                foliage: is_tree_card,
                billboard: is_tree_card,
                racing_line: is_racing_line,
                track_blend,
                terrain_blend,
            });
        }

        if !visual
            .meshes
            .iter()
            .any(|mesh| mesh.name.eq_ignore_ascii_case("mountains"))
        {
            if let Some(mountains) = background_mountains(manifest) {
                stats.vertices += mountains.vertices.len() as u32;
                stats.triangles += (mountains.indices.len() / 3) as u32;
                stats.draw_calls += 1;
                meshes.push(mountains);
            }
        }

        // Imported tracks (GLB/pack) have no procedural edge markings. Derive
        // white/yellow lines from the asphalt boundary unless the visual
        // already carries edge-line meshes (the procedural track editor).
        let has_edge_lines = visual
            .meshes
            .iter()
            .any(|mesh| mesh.name.to_ascii_lowercase().starts_with("edge_line_"));
        if !has_edge_lines {
            if let Some((white, yellow)) = imported_asphalt_edge_meshes(visual) {
                for mesh in [white, yellow] {
                    stats.vertices += mesh.vertices.len() as u32;
                    stats.triangles += (mesh.indices.len() / 3) as u32;
                    stats.draw_calls += 1;
                    meshes.push(mesh);
                }
            }
        }

        let mut vegetation = None;
        let mut mass_foliage = None;
        let mut authored_tree_count = 0usize;
        if style_spike {
            let seed = manifest.id.bytes().fold(0x9e37_79b9_u64, |hash, byte| {
                hash.wrapping_mul(0x100_0000_01b3).wrapping_add(byte as u64)
            });
            let built = crate::vegetation::build(visual, metadata, collision, seed);
            let texture_index = textures.len();
            textures.push(built.texture);
            let mut mass = built.mass;
            mass.texture = texture_index;
            let mesh_start = meshes.len();
            let mut groups = VegetationGroups {
                trees: built.trees,
                bushes: built.bushes,
                candidates: built.candidates,
                collision_candidates: built.collision_candidates,
                visual_candidates: built.visual_candidates,
                near_candidates: built.near_candidates,
                mid_candidates: built.mid_candidates,
                far_candidates: built.far_candidates,
                min_candidate_distance: built.min_candidate_distance,
                sample_candidate: built.sample_candidate,
                ..VegetationGroups::default()
            };
            for (index, mut mesh) in built.meshes.into_iter().enumerate() {
                if mesh.texture.is_some() {
                    mesh.texture = Some(texture_index);
                }
                stats.vertices += mesh.vertices.len() as u32;
                stats.triangles += (mesh.indices.len() / 3) as u32;
                stats.draw_calls += 1;
                meshes.push(mesh);
                let scene_index = mesh_start + index;
                if built.tiers[0].contains(&index) {
                    groups.near.push(scene_index);
                } else if built.tiers[1].contains(&index) {
                    groups.mid.push(scene_index);
                } else if built.tiers[2].contains(&index) {
                    groups.far.push(scene_index);
                }
            }
            vegetation = Some(groups);
            mass_foliage = Some(mass);
        } else if has_authored_trees {
            // Authored tree placements take precedence over procedural mass
            // conifers; the synthetic tree_placements mesh is not drawable.
            let mut mass = crate::vegetation::build_authored_mass(&authored_placements);
            let texture_index = textures.len();
            textures.push(crate::vegetation::foliage_atlas());
            mass.texture = texture_index;
            authored_tree_count = mass.authored_trees;
            mass_foliage = Some(mass);
        } else if conifer_trees {
            // Procedural conifer mode for tracks without authored placements.
            // Static near/mid/far legacy broadleaf meshes are not added.
            let seed = manifest.id.bytes().fold(0x9e37_79b9_u64, |hash, byte| {
                hash.wrapping_mul(0x100_0000_01b3).wrapping_add(byte as u64)
            });
            let built = crate::vegetation::build(visual, metadata, collision, seed);
            let texture_index = textures.len();
            textures.push(built.texture);
            let mut mass = built.mass;
            mass.texture = texture_index;
            let groups = VegetationGroups {
                trees: built.trees,
                bushes: built.bushes,
                candidates: built.candidates,
                collision_candidates: built.collision_candidates,
                visual_candidates: built.visual_candidates,
                near_candidates: built.near_candidates,
                mid_candidates: built.mid_candidates,
                far_candidates: built.far_candidates,
                min_candidate_distance: built.min_candidate_distance,
                sample_candidate: built.sample_candidate,
                ..VegetationGroups::default()
            };
            vegetation = Some(groups);
            mass_foliage = Some(mass);
        }
        stats.textures = textures.len() as u32;

        let mut lines = Vec::new();
        add_axes(&mut lines);
        add_bounds(&mut lines, manifest);
        add_spawn(&mut lines, metadata);
        add_collision(&mut lines, collision);

        let camera = build_camera(metadata);
        let grass = crate::grass::GrassField::new(collision, metadata);
        let debug_info = json!({
            "asset": { "id": manifest.id, "kind": "Track" },
            "stats": {
                "vertices": stats.vertices,
                "triangles": stats.triangles,
                "drawCalls": stats.draw_calls,
                "textures": stats.textures,
                "texturedMeshes": meshes.iter().filter(|mesh| mesh.texture.is_some()).count(),
                "outlinedMeshes": meshes.iter().filter(|mesh| mesh.outline.is_some()).count(),
                "collisionTriangles": stats.collision_triangles,
                "grassBlades": grass.len(),
                "grassChunks": grass.chunks().len(),
            },
            "bounds": { "min": manifest.bounds.min, "max": manifest.bounds.max },
            "surfaces": metadata.surfaces.iter().map(|surface| json!({
                "id": surface.id,
                "name": surface.name,
                "friction": surface.friction,
                "roughness": surface.roughness,
            })).collect::<Vec<_>>(),
            "spawns": metadata.spawns.iter().map(|spawn| json!({
                "name": spawn.name,
                "position": spawn.position,
                "rotation": spawn.rotation_xyzw,
            })).collect::<Vec<_>>(),
            "cameras": metadata.cameras.iter().map(|camera| json!({
                "name": camera.name,
                "position": camera.position,
                "target": camera.target,
                "fovY": camera.fov_y,
            })).collect::<Vec<_>>(),
            "treeMode": if authored_tree_count > 0 {
                "authored"
            } else if conifer_trees {
                "conifer"
            } else {
                "legacy"
            },
            "authoredTrees": authored_tree_count,
            "meshes": visual.meshes.iter()
                .filter(|mesh| style_spike || mesh.name != "tree_placements")
                .map(|mesh| json!({
                    "name": mesh.name,
                    "vertices": mesh.vertex_count,
                    "triangles": mesh.index_count / 3,
                    "material": mesh.material,
                })).collect::<Vec<_>>(),
            "vegetation": vegetation.as_ref().map(|groups| json!({
                "trees": groups.trees,
                "bushes": groups.bushes,
                "candidates": groups.candidates,
                "collisionCandidates": groups.collision_candidates,
                "visualCandidates": groups.visual_candidates,
                "nearCandidates": groups.near_candidates,
                "midCandidates": groups.mid_candidates,
                "farCandidates": groups.far_candidates,
                "minCandidateDistance": groups.min_candidate_distance,
                "sampleCandidate": groups.sample_candidate,
                "nearMeshes": groups.near.len(),
                "midMeshes": groups.mid.len(),
                "farMeshes": groups.far.len(),
            })),
            "massFoliage": mass_foliage.as_ref().map(|mass| json!({
                "authoredTrees": mass.authored_trees,
                "trees": {
                    "instances": mass.tree_instances.len(),
                    "layers": mass.tree_layer_ends.len(),
                    "layerEnds": mass.tree_layer_ends,
                },
                "bushes": {
                    "instances": mass.bush_instances.len(),
                    "layers": mass.bush_layer_ends.len(),
                    "layerEnds": mass.bush_layer_ends,
                },
            })),
            "warnings": manifest.warnings,
        })
        .to_string();

        let camera = if style_spike {
            style_camera(metadata).unwrap_or(camera)
        } else {
            camera
        };

        Ok(Scene {
            meshes,
            textures,
            lines,
            grass,
            camera,
            debug_info,
            wheels: Vec::new(),
            garage_bays: Vec::new(),
            car_mesh_range: None,
            stats,
            car_rig: None,
            car_rigs: Vec::new(),
            vegetation,
            mass_foliage,
            style_car_transform: None,
            style_car_bounds: None,
        })
    }
}

fn style_camera(metadata: &TrackMetadata) -> Option<Camera> {
    let spawn = metadata.spawns.first()?;
    let position = Vec3::from_array(spawn.position);
    let rotation = Quat::from_xyzw(
        spawn.rotation_xyzw[0],
        spawn.rotation_xyzw[1],
        spawn.rotation_xyzw[2],
        spawn.rotation_xyzw[3],
    );
    let rotation = if rotation.length_squared() > 1e-6 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    };
    let forward = rotation * Vec3::NEG_Z;
    let right = rotation * Vec3::X;
    Some(Camera {
        eye: (position + Vec3::Y * 9.5 - forward * 24.0 + right * 17.0).to_array(),
        target: (position + forward * 20.0 + Vec3::Y * 2.0).to_array(),
        fov_y: 0.9,
    })
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mountain_noise(x: f32, z: f32) -> f32 {
    let ridge = (x * 0.0031 + z * 0.0017).sin() * 0.45
        + (x * 0.0073 - z * 0.0051).sin() * 0.28
        + (x * 0.0157 + z * 0.0113).sin() * 0.17
        + (x * 0.0290 + z * 0.0230).sin() * 0.10;
    (ridge * 0.5 + 0.5).clamp(0.0, 1.0)
}

fn mountain_height_at(
    x: f32,
    z: f32,
    center_x: f32,
    center_z: f32,
    rise_start: f32,
    outer_radius: f32,
) -> f32 {
    let radius = ((x - center_x).powi(2) + (z - center_z).powi(2)).sqrt();
    let t = ((radius - rise_start) / (outer_radius - rise_start)).clamp(0.0, 1.0);
    let envelope = smoothstep(0.0, 0.25, t) * (1.0 - smoothstep(0.88, 1.0, t));
    envelope * (25.0 + 110.0 * mountain_noise(x, z).powf(1.35))
}

fn background_mountains(manifest: &AssetManifest) -> Option<MeshData> {
    let bounds = manifest.bounds;
    if !bounds.min[0].is_finite()
        || !bounds.min[2].is_finite()
        || !bounds.max[0].is_finite()
        || !bounds.max[2].is_finite()
    {
        return None;
    }
    let center_x = (bounds.min[0] + bounds.max[0]) * 0.5;
    let center_z = (bounds.min[2] + bounds.max[2]) * 0.5;
    let half_x = (bounds.max[0] - bounds.min[0]) * 0.5;
    let half_z = (bounds.max[2] - bounds.min[2]) * 0.5;
    let inner_radius = (half_x.min(half_z) * 0.75).max(50.0);
    let rise_start = half_x.max(half_z) + 70.0;
    let outer_radius = rise_start + 3400.0;
    let base_y = bounds.min[1] - 0.5;
    let segments = 128usize;
    let rings = 24usize;
    let row = segments + 1;
    let mut vertices = Vec::with_capacity(row * (rings + 1));
    let mut indices = Vec::with_capacity(segments * rings * 6);
    for ring in 0..=rings {
        let radial = ring as f32 / rings as f32;
        let radius = inner_radius + (outer_radius - inner_radius) * radial.powf(1.6);
        for segment in 0..=segments {
            let angle = segment as f32 / segments as f32 * std::f32::consts::TAU;
            let x = center_x + radius * angle.cos();
            let z = center_z + radius * angle.sin();
            let rise = mountain_height_at(x, z, center_x, center_z, rise_start, outer_radius);
            let epsilon = 20.0;
            let dx =
                (mountain_height_at(x + epsilon, z, center_x, center_z, rise_start, outer_radius)
                    - mountain_height_at(
                        x - epsilon,
                        z,
                        center_x,
                        center_z,
                        rise_start,
                        outer_radius,
                    ))
                    / (epsilon * 2.0);
            let dz =
                (mountain_height_at(x, z + epsilon, center_x, center_z, rise_start, outer_radius)
                    - mountain_height_at(
                        x,
                        z - epsilon,
                        center_x,
                        center_z,
                        rise_start,
                        outer_radius,
                    ))
                    / (epsilon * 2.0);
            let normal = Vec3::new(-dx, 1.0, -dz).normalize_or_zero();
            let rock = smoothstep(8.0, 50.0, rise);
            let color = Vec3::from_array([0.12, 0.20, 0.09])
                .lerp(Vec3::from_array([0.07, 0.10, 0.14]), rock);
            vertices.push(MeshVertex {
                position: [x, base_y + rise, z],
                normal: normal.to_array(),
                color: color.to_array(),
                uv: [segment as f32 / segments as f32, radial],
                wind: [0.0, 0.0],
            });
        }
    }
    for ring in 0..rings {
        for segment in 0..segments {
            let base = (ring * row + segment) as u32;
            let next = ((ring + 1) * row + segment) as u32;
            indices.extend_from_slice(&[base, next, next + 1, base, next + 1, base + 1]);
        }
    }
    Some(MeshData {
        name: String::from("mountains"),
        vertices,
        indices,
        model: Mat4::IDENTITY,
        texture: None,
        grass_texture: None,
        outline: None,
        alpha: 1.0,
        emissive: [0.0; 3],
        casts_static_shadow: false,
        casts_dynamic_shadow: false,
        is_decal: false,
        foliage: false,
        billboard: false,
        racing_line: false,
        track_blend: None,
        terrain_blend: None,
    })
}

pub(crate) fn build_vertices(buffers: &MeshBuffers, color: [f32; 3]) -> Vec<MeshVertex> {
    buffers
        .positions
        .iter()
        .enumerate()
        .map(|(index, position)| MeshVertex {
            position: *position,
            normal: buffers
                .normals
                .get(index)
                .copied()
                .unwrap_or([0.0, 1.0, 0.0]),
            color: buffers.colors.get(index).copied().unwrap_or(color),
            uv: buffers.uvs.get(index).copied().unwrap_or([0.0, 0.0]),
            wind: [0.0, 0.0],
        })
        .collect()
}

pub(crate) fn scene_texture(texture: &TextureRef) -> Result<SceneTexture, String> {
    let expected = (texture.width as usize)
        .checked_mul(texture.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| format!("texture {} dimensions overflow", texture.name))?;
    if texture.width == 0 || texture.height == 0 {
        return Err(format!("texture {} has zero dimensions", texture.name));
    }
    if texture.rgba8.len() != expected {
        return Err(format!(
            "texture {} has {} bytes; expected {expected}",
            texture.name,
            texture.rgba8.len()
        ));
    }
    Ok(SceneTexture {
        width: texture.width,
        height: texture.height,
        rgba8: texture.rgba8.clone(),
        srgb: true,
    })
}

pub(crate) fn build_outline(buffers: &MeshBuffers) -> Option<OutlineMesh> {
    if buffers.positions.is_empty() || buffers.indices.is_empty() {
        return None;
    }
    let mut welded = Vec::with_capacity(buffers.positions.len());
    let mut sums = Vec::<[f32; 3]>::with_capacity(buffers.positions.len());
    let mut map = HashMap::with_capacity(buffers.positions.len());
    let mut remap = Vec::with_capacity(buffers.positions.len());

    for (index, position) in buffers.positions.iter().enumerate() {
        let key = (
            (position[0] * 10_000.0).round() as i64,
            (position[1] * 10_000.0).round() as i64,
            (position[2] * 10_000.0).round() as i64,
        );
        let welded_index = *map.entry(key).or_insert_with(|| {
            welded.push(OutlineVertex {
                position: *position,
                normal: [0.0, 1.0, 0.0],
            });
            sums.push([0.0; 3]);
            welded.len() - 1
        });
        let normal = buffers
            .normals
            .get(index)
            .copied()
            .unwrap_or([0.0, 1.0, 0.0]);
        sums[welded_index][0] += normal[0];
        sums[welded_index][1] += normal[1];
        sums[welded_index][2] += normal[2];
        remap.push(welded_index as u32);
    }

    for (vertex, sum) in welded.iter_mut().zip(sums.iter()) {
        let length = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
        if length > 1e-6 {
            vertex.normal = [sum[0] / length, sum[1] / length, sum[2] / length];
        }
    }

    let indices = buffers
        .indices
        .iter()
        .map(|index| remap.get(*index as usize).copied().unwrap_or(0))
        .collect();
    Some(OutlineMesh {
        vertices: welded,
        indices,
    })
}

const IMPORTED_EDGE_LINE_LIFT: f32 = 0.025;
// Same tight inset/width as the procedural track-editor lines.
const IMPORTED_EDGE_LINE_INSET: f32 = 0.05;
const IMPORTED_EDGE_LINE_WIDTH: f32 = 0.14;
const IMPORTED_EDGE_LINE_WHITE_COLOR: [f32; 3] = [0.92, 0.92, 0.92];
const IMPORTED_EDGE_LINE_YELLOW_COLOR: [f32; 3] = [0.95, 0.78, 0.12];

struct EdgeLineMesh {
    name: &'static str,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
struct AsphaltEdge {
    centroid: Vec3,
    normal: Vec3,
    count: u32,
}

#[derive(Debug, Clone, Copy)]
struct BoundaryEdge {
    a_index: u32,
    b_index: u32,
    a: Vec3,
    b: Vec3,
    inward: Vec3,
    normal: Vec3,
}

#[derive(Debug, Clone, Copy)]
struct EdgeBand {
    inner: f32,
    outer: f32,
    color: [f32; 3],
}

fn is_asphalt_surface(visual: &TrackVisual, mesh: &MeshRef) -> bool {
    if mesh.name.to_ascii_lowercase().contains("asphalt") {
        return true;
    }
    visual
        .materials
        .get(mesh.material as usize)
        .is_some_and(|material| material.name.to_ascii_lowercase().contains("asphalt"))
}

fn welded_position_key(position: [f32; 3]) -> [i64; 3] {
    [
        (position[0] * 1000.0).round() as i64,
        (position[1] * 1000.0).round() as i64,
        (position[2] * 1000.0).round() as i64,
    ]
}

/// Build one thin line per imported asphalt boundary side: white on the left,
/// yellow on the right. Boundary edges are welded across every asphalt mesh so
/// seams between adjacent asphalt meshes do not produce interior lines.
///
/// Boundary edges are traced into loops. Each loop is oriented so the asphalt
/// lies to the left of travel; its signed area in XZ then distinguishes the
/// two sides. The convention is negative (clockwise, outer/left boundary) ->
/// white, positive (counter-clockwise, inner/right boundary) -> yellow, which
/// yields white-left/yellow-right for a standard counter-clockwise circuit.
/// Open loops use the same signed-area fallback with an implicit closing edge,
/// so every boundary edge still yields exactly one colour instead of a
/// white+yellow pair.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn imported_asphalt_edge_meshes(visual: &TrackVisual) -> Option<(MeshData, MeshData)> {
    let mut welded: Vec<Vec3> = Vec::new();
    let mut weld_map: HashMap<[i64; 3], u32> = HashMap::new();
    let mut edges: HashMap<(u32, u32), AsphaltEdge> = HashMap::new();

    for (mesh, buffers) in visual.meshes.iter().zip(visual.mesh_buffers.iter()) {
        if !is_asphalt_surface(visual, mesh) || buffers.indices.len() < 3 {
            continue;
        }
        let mut remap = Vec::with_capacity(buffers.positions.len());
        for position in &buffers.positions {
            let key = welded_position_key(*position);
            let index = *weld_map.entry(key).or_insert_with(|| {
                welded.push(Vec3::from_array(*position));
                (welded.len() - 1) as u32
            });
            remap.push(index);
        }
        for triangle in buffers.indices.chunks_exact(3) {
            let (Some(&ia), Some(&ib), Some(&ic)) = (
                remap.get(triangle[0] as usize),
                remap.get(triangle[1] as usize),
                remap.get(triangle[2] as usize),
            ) else {
                continue;
            };
            if ia == ib || ib == ic || ia == ic {
                continue;
            }
            let a = welded[ia as usize];
            let b = welded[ib as usize];
            let c = welded[ic as usize];
            let normal = (b - a).cross(c - a);
            if normal.length_squared() < 1e-12 {
                continue;
            }
            let normal = normal.normalize();
            let centroid = (a + b + c) / 3.0;
            for (from, to) in [(ia, ib), (ib, ic), (ic, ia)] {
                let key = if from < to { (from, to) } else { (to, from) };
                edges
                    .entry(key)
                    .and_modify(|edge| edge.count += 1)
                    .or_insert(AsphaltEdge {
                        centroid,
                        normal,
                        count: 1,
                    });
            }
        }
    }

    // Deterministic boundary ordering: HashMap iteration order must not leak
    // into loop tracing or open-loop fallback decisions.
    let mut boundary_keys: Vec<(u32, u32)> = edges
        .iter()
        .filter(|(_, edge)| edge.count == 1)
        .map(|(key, _)| *key)
        .collect();
    boundary_keys.sort_unstable();

    let mut boundary: Vec<BoundaryEdge> = Vec::new();
    let mut adjacency: HashMap<u32, Vec<usize>> = HashMap::new();
    for key in boundary_keys {
        let edge = &edges[&key];
        let a = welded[key.0 as usize];
        let b = welded[key.1 as usize];
        let along = b - a;
        let length = along.length();
        if length < 1e-4 {
            continue;
        }
        let along = along / length;
        let midpoint = (a + b) * 0.5;
        let toward_center = edge.centroid - midpoint;
        let inward = toward_center - along * toward_center.dot(along);
        if inward.length_squared() < 1e-8 {
            continue;
        }
        let inward = inward.normalize();
        // The raw triangle normal may face down; point it up for shading.
        let normal = if edge.normal.y < 0.0 {
            -edge.normal
        } else {
            edge.normal
        };
        let id = boundary.len();
        boundary.push(BoundaryEdge {
            a_index: key.0,
            b_index: key.1,
            a,
            b,
            inward,
            normal,
        });
        adjacency.entry(key.0).or_default().push(id);
        adjacency.entry(key.1).or_default().push(id);
    }

    if boundary.is_empty() {
        return None;
    }

    let mut white = EdgeLineMesh {
        name: "edge_line_white",
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let mut yellow = EdgeLineMesh {
        name: "edge_line_yellow",
        vertices: Vec::new(),
        indices: Vec::new(),
    };

    let mut visited = vec![false; boundary.len()];
    for start in 0..boundary.len() {
        if visited[start] {
            continue;
        }

        let mut loop_edges: Vec<(usize, Vec3, Vec3)> = Vec::new();
        let mut current_edge = start;
        let mut current_vertex = boundary[start].a_index;
        let start_vertex = current_vertex;
        let mut closed = false;
        loop {
            if visited[current_edge] || loop_edges.len() > boundary.len() {
                break;
            }
            visited[current_edge] = true;
            let edge = &boundary[current_edge];
            let (to, from_pos, to_pos) = if edge.a_index == current_vertex {
                (edge.b_index, edge.a, edge.b)
            } else {
                (edge.a_index, edge.b, edge.a)
            };
            loop_edges.push((current_edge, from_pos, to_pos));
            if to == start_vertex {
                closed = true;
                break;
            }
            let next = adjacency
                .get(&to)
                .and_then(|incident| incident.iter().copied().filter(|id| !visited[*id]).min());
            let Some(next) = next else {
                break;
            };
            current_edge = next;
            current_vertex = to;
        }

        // Orient the loop so the asphalt is on the left of travel. This makes
        // the signed area independent of the arbitrary trace start/direction.
        let mut score = 0.0;
        for (id, from, to) in &loop_edges {
            let direction = (*to - *from).normalize_or_zero();
            let left = Vec3::new(direction.z, 0.0, -direction.x);
            score += boundary[*id].inward.dot(left);
        }
        if score < 0.0 {
            loop_edges.reverse();
            for edge in &mut loop_edges {
                std::mem::swap(&mut edge.1, &mut edge.2);
            }
        }

        let mut points: Vec<Vec3> = loop_edges.iter().map(|(_, from, _)| *from).collect();
        if !closed {
            if let Some((_, _, last)) = loop_edges.last() {
                points.push(*last);
            }
        }
        let mut area = 0.0;
        for index in 0..points.len() {
            let a = points[index];
            let b = points[(index + 1) % points.len()];
            area += a.x * b.z - b.x * a.z;
        }

        let (target, color) = if area >= 0.0 {
            (&mut yellow, IMPORTED_EDGE_LINE_YELLOW_COLOR)
        } else {
            (&mut white, IMPORTED_EDGE_LINE_WHITE_COLOR)
        };
        for (id, _, _) in &loop_edges {
            let edge = &boundary[*id];
            append_edge_band(
                target,
                edge.a,
                edge.b,
                edge.inward,
                edge.normal,
                EdgeBand {
                    inner: IMPORTED_EDGE_LINE_INSET,
                    outer: IMPORTED_EDGE_LINE_INSET + IMPORTED_EDGE_LINE_WIDTH,
                    color,
                },
            );
        }
    }

    Some((into_edge_mesh_data(white), into_edge_mesh_data(yellow)))
}

fn append_edge_band(
    mesh: &mut EdgeLineMesh,
    a: Vec3,
    b: Vec3,
    inward: Vec3,
    normal: Vec3,
    band: EdgeBand,
) {
    let lift = Vec3::Y * IMPORTED_EDGE_LINE_LIFT;
    let normal = normal.to_array();
    let base = mesh.vertices.len() as u32;
    for (point, offset) in [
        (a, band.inner),
        (b, band.inner),
        (a, band.outer),
        (b, band.outer),
    ] {
        let position = point + inward * offset + lift;
        mesh.vertices.push(MeshVertex {
            position: position.to_array(),
            normal,
            color: band.color,
            uv: [0.0, 0.0],
            wind: [0.0, 0.0],
        });
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
}

fn into_edge_mesh_data(mesh: EdgeLineMesh) -> MeshData {
    MeshData {
        name: mesh.name.to_string(),
        vertices: mesh.vertices,
        indices: mesh.indices,
        model: Mat4::IDENTITY,
        texture: None,
        grass_texture: None,
        outline: None,
        alpha: 1.0,
        emissive: [0.0; 3],
        casts_static_shadow: false,
        casts_dynamic_shadow: false,
        is_decal: false,
        foliage: false,
        billboard: false,
        racing_line: false,
        track_blend: None,
        terrain_blend: None,
    }
}

/// Imported terrain mask resolution target in world metres per texel.
const TERRAIN_MASK_METERS_PER_PIXEL: f32 = 0.25;
const TERRAIN_MASK_MIN_SIZE: u32 = 512;
const TERRAIN_MASK_MAX_SIZE: u32 = 2048;
/// Blur sigma for the dirt/grass transition, matching the lab's default.
const TERRAIN_BLEND_WIDTH_METERS: f32 = 0.7;

#[derive(Debug, Clone)]
struct ImportedTerrainBlend {
    dirt_texture: usize,
    grass_texture: usize,
    dirt_meshes: Vec<usize>,
    grass_meshes: Vec<usize>,
    mask_min: [f32; 2],
    mask_size: f32,
}

impl ImportedTerrainBlend {
    fn contains(&self, mesh_index: usize) -> bool {
        self.dirt_meshes.contains(&mesh_index) || self.grass_meshes.contains(&mesh_index)
    }
}

fn surface_matches(visual: &TrackVisual, mesh: &MeshRef, needle: &str) -> bool {
    if mesh.name.to_ascii_lowercase().contains(needle) {
        return true;
    }
    visual
        .materials
        .get(mesh.material as usize)
        .is_some_and(|material| material.name.to_ascii_lowercase().contains(needle))
}

/// Find imported dirt/grass surface pairs and their bounds. Returns `None`
/// unless both surfaces exist and each carries a base-colour texture to blend.
fn imported_terrain_blend(visual: &TrackVisual) -> Option<ImportedTerrainBlend> {
    let mut dirt_texture = None;
    let mut grass_texture = None;
    let mut dirt_meshes = Vec::new();
    let mut grass_meshes = Vec::new();
    let mut min_x = f32::INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_z = f32::NEG_INFINITY;

    for (mesh_index, (mesh, buffers)) in visual
        .meshes
        .iter()
        .zip(visual.mesh_buffers.iter())
        .enumerate()
    {
        if buffers.positions.is_empty() {
            continue;
        }
        let is_background_terrain = mesh.name.to_ascii_lowercase().contains("0grassext");
        let is_dirt = surface_matches(visual, mesh, "dirt");
        let is_grass = !is_background_terrain && surface_matches(visual, mesh, "grass");
        if is_dirt == is_grass {
            continue;
        }
        let Some(texture) = visual
            .materials
            .get(mesh.material as usize)
            .and_then(|material| material.base_color_texture)
            .map(|index| index as usize)
        else {
            continue;
        };
        if texture >= visual.textures.len() {
            continue;
        }
        if is_dirt {
            dirt_texture.get_or_insert(texture);
            dirt_meshes.push(mesh_index);
        } else {
            grass_texture.get_or_insert(texture);
            grass_meshes.push(mesh_index);
        }
        for position in &buffers.positions {
            min_x = min_x.min(position[0]);
            min_z = min_z.min(position[2]);
            max_x = max_x.max(position[0]);
            max_z = max_z.max(position[2]);
        }
    }

    let dirt_texture = dirt_texture?;
    let grass_texture = grass_texture?;
    if dirt_meshes.is_empty()
        || grass_meshes.is_empty()
        || !min_x.is_finite()
        || !min_z.is_finite()
        || !max_x.is_finite()
        || !max_z.is_finite()
    {
        return None;
    }
    let mask_size = (max_x - min_x).max(max_z - min_z).max(1e-3);
    Some(ImportedTerrainBlend {
        dirt_texture,
        grass_texture,
        dirt_meshes,
        grass_meshes,
        mask_min: [min_x, min_z],
        mask_size,
    })
}

/// Rasterise the dirt/grass split into a linear world-space mask and blur the
/// seam. Deterministic: mesh order, pixel order and the mask are fixed.
fn build_terrain_mask(visual: &TrackVisual, plan: &ImportedTerrainBlend) -> SceneTexture {
    let resolution = ((plan.mask_size / TERRAIN_MASK_METERS_PER_PIXEL).round() as u32)
        .clamp(TERRAIN_MASK_MIN_SIZE, TERRAIN_MASK_MAX_SIZE);
    let mut mask = vec![0.0f32; (resolution * resolution) as usize];
    // Grass first, then dirt so a shared boundary resolves to the dirt side,
    // mirroring the lab's paint order before the blur.
    for (value, meshes) in [(1.0, &plan.grass_meshes), (0.0, &plan.dirt_meshes)] {
        for &mesh_index in meshes {
            if let Some(buffers) = visual.mesh_buffers.get(mesh_index) {
                rasterize_terrain_surface(&mut mask, resolution, plan, buffers, value);
            }
        }
    }
    let meters_per_pixel = plan.mask_size / resolution as f32;
    let sigma = TERRAIN_BLEND_WIDTH_METERS / meters_per_pixel.max(1e-6);
    blur_terrain_mask(&mut mask, resolution as usize, sigma);
    let mut rgba8 = Vec::with_capacity(mask.len() * 4);
    let row = resolution as usize;
    for (index, value) in mask.into_iter().enumerate() {
        let px = (index % row) as f32;
        let py = (index / row) as f32;
        let world_x = plan.mask_min[0] + (px + 0.5) * meters_per_pixel;
        let world_z = plan.mask_min[1] + (py + 0.5) * meters_per_pixel;
        let [macro_noise, stroke, dry] = terrain_painterly_channels(world_x, world_z);
        let r = to_unorm8(value);
        let g = to_unorm8(macro_noise);
        let b = to_unorm8(stroke);
        let a = to_unorm8(dry);
        rgba8.extend_from_slice(&[r, g, b, a]);
    }
    SceneTexture {
        width: resolution,
        height: resolution,
        rgba8,
        srgb: false,
    }
}

fn to_unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Deterministic integer hash used by the CPU value noise below. No external
/// dependency and no randomised seed: the same world position always maps to
/// the same painterly channels.
fn terrain_hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// Bilinear value noise with smoothstep interpolation in world space.
fn terrain_value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let zi = z.floor();
    let fx = x - xi;
    let fz = z - zi;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let x0 = xi as i32;
    let z0 = zi as i32;
    let a = terrain_hash(x0, z0, seed);
    let b = terrain_hash(x0 + 1, z0, seed);
    let c = terrain_hash(x0, z0 + 1, seed);
    let d = terrain_hash(x0 + 1, z0 + 1, seed);
    let top = a + (b - a) * ux;
    let bottom = c + (d - c) * ux;
    top + (bottom - top) * uz
}

/// Painterly channels stored next to the blurred dirt/grass weight:
/// macro noise, an anisotropic stroke signal, and a combined dry/ochre signal.
///
/// The stroke frame uses a fixed rotated world-space direction, not the track
/// direction, so the pattern reads as terrain paint rather than mowing lines.
fn terrain_painterly_channels(world_x: f32, world_z: f32) -> [f32; 3] {
    // Fixed unit direction ~36.9 degrees in world XZ.
    const ALONG_X: f32 = 0.8;
    const ALONG_Z: f32 = 0.6;
    let along = world_x * ALONG_X + world_z * ALONG_Z;
    let across = -world_x * ALONG_Z + world_z * ALONG_X;
    let macro_noise = terrain_value_noise(world_x * 0.035, world_z * 0.035, 0x51ed_2701);
    let stroke_raw = terrain_value_noise(along * 0.045, across * 0.42, 0xb529_7a4d);
    let stroke = (0.5 + (stroke_raw - 0.5) * 1.6).clamp(0.0, 1.0);
    let fine = terrain_value_noise(world_x * 1.1, world_z * 1.1, 0x68e3_1da4);
    let dry = (macro_noise * 0.50 + stroke * 0.32 + fine * 0.18).clamp(0.0, 1.0);
    [macro_noise, stroke, dry]
}

fn rasterize_terrain_surface(
    mask: &mut [f32],
    resolution: u32,
    plan: &ImportedTerrainBlend,
    buffers: &MeshBuffers,
    value: f32,
) {
    let resolution_f = resolution as f32;
    let size = plan.mask_size.max(1e-6);
    let to_pixel = |position: [f32; 3]| {
        (
            (position[0] - plan.mask_min[0]) / size * resolution_f,
            (position[2] - plan.mask_min[1]) / size * resolution_f,
        )
    };
    let last = resolution as i32 - 1;
    for triangle in buffers.indices.as_chunks::<3>().0 {
        let (Some(a), Some(b), Some(c)) = (
            buffers.positions.get(triangle[0] as usize),
            buffers.positions.get(triangle[1] as usize),
            buffers.positions.get(triangle[2] as usize),
        ) else {
            continue;
        };
        let a = to_pixel(*a);
        let b = to_pixel(*b);
        let c = to_pixel(*c);
        let area = edge_function(a, b, c);
        if area.abs() < 1e-9 {
            continue;
        }
        let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as i32;
        let max_x = a.0.max(b.0).max(c.0).ceil().min(last as f32) as i32;
        let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as i32;
        let max_y = a.1.max(b.1).max(c.1).ceil().min(last as f32) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let point = (x as f32 + 0.5, y as f32 + 0.5);
                let d0 = edge_function(b, c, point);
                let d1 = edge_function(c, a, point);
                let d2 = edge_function(a, b, point);
                let inside =
                    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0);
                if inside {
                    mask[(y as usize) * resolution as usize + x as usize] = value;
                }
            }
        }
    }
}

fn edge_function(a: (f32, f32), b: (f32, f32), point: (f32, f32)) -> f32 {
    (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0)
}

/// Three separable box passes approximate a Gaussian without a large kernel.
fn blur_terrain_mask(mask: &mut [f32], size: usize, sigma_pixels: f32) {
    if size == 0 || sigma_pixels <= 0.01 {
        return;
    }
    let radius = (((4.0 * sigma_pixels * sigma_pixels + 1.0).sqrt() - 1.0) * 0.5)
        .round()
        .max(1.0) as usize;
    let radius = radius.min(size.saturating_sub(1));
    if radius == 0 {
        return;
    }
    let mut scratch = vec![0.0f32; mask.len()];
    for _ in 0..3 {
        box_blur_horizontal(mask, &mut scratch, size, radius);
        box_blur_vertical(&scratch, mask, size, radius);
    }
}

fn box_blur_horizontal(src: &[f32], dst: &mut [f32], size: usize, radius: usize) {
    let window = (radius * 2 + 1) as f32;
    let last = size as isize - 1;
    for y in 0..size {
        let row = y * size;
        let mut sum = 0.0f32;
        for offset in -(radius as isize)..=(radius as isize) {
            sum += src[row + offset.clamp(0, last) as usize];
        }
        for x in 0..size {
            dst[row + x] = sum / window;
            let remove = (x as isize - radius as isize).clamp(0, last) as usize;
            let add = (x as isize + radius as isize + 1).clamp(0, last) as usize;
            sum += src[row + add] - src[row + remove];
        }
    }
}

fn box_blur_vertical(src: &[f32], dst: &mut [f32], size: usize, radius: usize) {
    let window = (radius * 2 + 1) as f32;
    let last = size as isize - 1;
    for x in 0..size {
        let mut sum = 0.0f32;
        for offset in -(radius as isize)..=(radius as isize) {
            sum += src[offset.clamp(0, last) as usize * size + x];
        }
        for y in 0..size {
            dst[y * size + x] = sum / window;
            let remove = (y as isize - radius as isize).clamp(0, last) as usize;
            let add = (y as isize + radius as isize + 1).clamp(0, last) as usize;
            sum += src[add * size + x] - src[remove * size + x];
        }
    }
}

pub(crate) fn material_color(visual: &TrackVisual, index: usize) -> [f32; 3] {
    visual
        .materials
        .get(index)
        .map(|material| {
            [
                material.base_color[0],
                material.base_color[1],
                material.base_color[2],
            ]
        })
        .unwrap_or([1.0, 1.0, 1.0])
}

fn build_camera(metadata: &TrackMetadata) -> Camera {
    if let Some(camera) = metadata
        .cameras
        .iter()
        .find(|camera| camera.name == "start")
        .or_else(|| metadata.cameras.first())
    {
        return Camera {
            eye: camera.position,
            target: camera.target,
            fov_y: camera.fov_y,
        };
    }

    let spawn = metadata
        .spawns
        .first()
        .map(|spawn| spawn.position)
        .unwrap_or([0.0; 3]);
    Camera {
        eye: [spawn[0], spawn[1] + 6.0, spawn[2] + 14.0],
        target: [spawn[0], spawn[1] + 0.5, spawn[2] - 10.0],
        fov_y: 0.9,
    }
}

fn add_axes(lines: &mut Vec<LineVertex>) {
    let origin = [0.0, 0.05, 0.0];
    push_line(lines, origin, [10.0, 0.05, 0.0], [0.9, 0.15, 0.15]);
    push_line(lines, origin, [0.0, 10.0, 0.0], [0.15, 0.9, 0.15]);
    push_line(lines, origin, [0.0, 0.05, -10.0], [0.15, 0.35, 1.0]);
}

fn add_bounds(lines: &mut Vec<LineVertex>, manifest: &AssetManifest) {
    let min = manifest.bounds.min;
    let max = manifest.bounds.max;
    let color = [0.55, 0.6, 0.7];
    let corners = [
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], min[1], max[2]],
        [min[0], min[1], max[2]],
        [min[0], max[1], min[2]],
        [max[0], max[1], min[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (from, to) in edges {
        push_line(lines, corners[from], corners[to], color);
    }
}

fn add_spawn(lines: &mut Vec<LineVertex>, metadata: &TrackMetadata) {
    let Some(spawn) = metadata.spawns.first() else {
        return;
    };
    let origin = [
        spawn.position[0],
        spawn.position[1] + 0.05,
        spawn.position[2],
    ];
    let color = [1.0, 0.85, 0.2];
    push_line(
        lines,
        [origin[0] - 2.0, origin[1], origin[2]],
        [origin[0] + 2.0, origin[1], origin[2]],
        color,
    );
    push_line(
        lines,
        [origin[0], origin[1], origin[2] - 2.0],
        [origin[0], origin[1], origin[2] + 2.0],
        color,
    );
    push_line(
        lines,
        [origin[0], origin[1], origin[2]],
        [origin[0], origin[1] + 2.0, origin[2]],
        color,
    );

    let rotation = Quat::from_xyzw(
        spawn.rotation_xyzw[0],
        spawn.rotation_xyzw[1],
        spawn.rotation_xyzw[2],
        spawn.rotation_xyzw[3],
    );
    let rotation = if rotation.length_squared() > 1e-6 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    };
    let forward = rotation * Vec3::new(0.0, 0.0, -5.0);
    push_line(
        lines,
        origin,
        [
            origin[0] + forward.x,
            origin[1] + forward.y,
            origin[2] + forward.z,
        ],
        color,
    );
}

fn add_collision(lines: &mut Vec<LineVertex>, collision: &TrackCollision) {
    let triangle_count = collision.indices.len() / 3;
    for triangle in 0..triangle_count {
        let surface = collision.surface_ids.get(triangle).copied().unwrap_or(0);
        let color = surface_color(surface);
        let base = triangle * 3;
        let points = [
            collision_point(collision, collision.indices[base]),
            collision_point(collision, collision.indices[base + 1]),
            collision_point(collision, collision.indices[base + 2]),
        ];
        push_line(lines, points[0], points[1], color);
        push_line(lines, points[1], points[2], color);
        push_line(lines, points[2], points[0], color);
    }
}

fn collision_point(collision: &TrackCollision, index: u32) -> [f32; 3] {
    let point = collision
        .vertices
        .get(index as usize)
        .copied()
        .unwrap_or([0.0; 3]);
    [point[0], point[1] + 0.02, point[2]]
}

fn surface_color(surface: u16) -> [f32; 3] {
    match surface {
        0 => [0.2, 0.65, 1.0],
        1 => [1.0, 0.3, 0.2],
        2 => [1.0, 0.9, 0.2],
        3 => [0.8, 0.3, 1.0],
        4 => [0.2, 1.0, 0.7],
        5 => [0.2, 0.55, 0.7],
        6 => [0.7, 0.35, 0.2],
        7 => [0.55, 0.55, 1.0],
        8 => [1.0, 0.55, 0.1],
        9 => [0.2, 1.0, 0.35],
        10 => [1.0, 0.1, 0.9],
        _ => [0.9, 0.9, 0.9],
    }
}

pub(crate) fn push_line(
    lines: &mut Vec<LineVertex>,
    from: [f32; 3],
    to: [f32; 3],
    color: [f32; 3],
) {
    lines.push(LineVertex {
        position: from,
        color,
    });
    lines.push(LineVertex {
        position: to,
        color,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_welds_duplicate_positions() {
        let buffers = MeshBuffers {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 6],
            uvs: vec![[0.0, 0.0]; 6],
            colors: Vec::new(),
            indices: vec![0, 1, 2, 3, 4, 5],
        };
        let outline = build_outline(&buffers).expect("outline");
        assert_eq!(outline.vertices.len(), 3);
        assert_eq!(outline.indices, vec![0, 1, 2, 0, 1, 2]);
        assert_eq!(outline.vertices[0].normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn rejects_texture_with_wrong_byte_count() {
        let texture = TextureRef {
            name: String::from("bad"),
            mime: String::from("image/x-rgba8"),
            hash: [0; 32],
            width: 2,
            height: 2,
            rgba8: vec![0; 15],
        };
        assert!(scene_texture(&texture).is_err());
    }

    #[test]
    fn imported_asphalt_boundary_builds_edge_lines() {
        use sim_types::{Aabb, MaterialRef};

        // Square ring: a 10x10 asphalt slab with a 4x4 hole. The ring has two
        // boundary loops (outer + inner), so it exercises both line colours.
        let visual = TrackVisual {
            meshes: vec![MeshRef {
                name: String::from("surface_asphalt"),
                vertex_offset: 0,
                vertex_count: 8,
                index_offset: 0,
                index_count: 24,
                material: 0,
                bounds: Aabb {
                    min: [0.0, 0.0, 0.0],
                    max: [10.0, 0.0, 10.0],
                },
                lod: 0,
            }],
            materials: vec![MaterialRef {
                name: String::from("asphalt"),
                base_color: [0.2, 0.2, 0.2, 1.0],
                metallic: 0.0,
                roughness: 0.8,
                base_color_texture: None,
                outline: false,
            }],
            textures: Vec::new(),
            mesh_buffers: vec![MeshBuffers {
                positions: vec![
                    [0.0, 0.0, 0.0],
                    [10.0, 0.0, 0.0],
                    [10.0, 0.0, 10.0],
                    [0.0, 0.0, 10.0],
                    [3.0, 0.0, 3.0],
                    [7.0, 0.0, 3.0],
                    [7.0, 0.0, 7.0],
                    [3.0, 0.0, 7.0],
                ],
                normals: vec![[0.0, 1.0, 0.0]; 8],
                uvs: vec![[0.0, 0.0]; 8],
                colors: Vec::new(),
                indices: vec![
                    0, 1, 5, 0, 5, 4, // bottom ring band
                    1, 2, 6, 1, 6, 5, // right ring band
                    2, 3, 7, 2, 7, 6, // top ring band
                    3, 0, 4, 3, 4, 7, // left ring band
                ],
            }],
            instances: Vec::new(),
        };

        let (white, yellow) = imported_asphalt_edge_meshes(&visual).expect("edge line meshes");
        assert_eq!(white.name, "edge_line_white");
        assert_eq!(yellow.name, "edge_line_yellow");
        assert_eq!(white.vertices.len(), 16);
        assert_eq!(yellow.vertices.len(), 16);
        assert!(white.texture.is_none());
        assert!(white.outline.is_none());
        assert!(!white.casts_static_shadow);
        assert!(!white.casts_dynamic_shadow);
        assert!(white.texture.is_none());
        assert!(white.vertices.iter().all(|vertex| vertex.position[1] > 0.0));
        assert!(yellow
            .vertices
            .iter()
            .all(|vertex| vertex.position[1] > 0.0));
        assert!(white
            .vertices
            .iter()
            .all(|vertex| vertex.color == IMPORTED_EDGE_LINE_WHITE_COLOR));
        assert!(yellow
            .vertices
            .iter()
            .all(|vertex| vertex.color == IMPORTED_EDGE_LINE_YELLOW_COLOR));

        let outer_distance = |position: [f32; 3]| {
            position[0]
                .min(10.0 - position[0])
                .min(position[2])
                .min(10.0 - position[2])
        };
        let inner_distance = |position: [f32; 3]| {
            (position[0] - 3.0)
                .abs()
                .min((position[0] - 7.0).abs())
                .min((position[2] - 3.0).abs())
                .min((position[2] - 7.0).abs())
        };

        // Bands are rectangles per edge, so a corner vertex also touches the
        // adjacent boundary line. Pick the largest near-boundary line distance
        // per vertex to recover the perpendicular inset of its own band.
        let band_distance = |lines: [f32; 4]| {
            lines
                .into_iter()
                .filter(|distance| (0.0..=0.25).contains(distance))
                .fold(0.0_f32, f32::max)
        };
        let outer_band = |position: [f32; 3]| {
            band_distance([
                position[0],
                10.0 - position[0],
                position[2],
                10.0 - position[2],
            ])
        };
        let inner_band = |position: [f32; 3]| {
            band_distance([
                (position[0] - 3.0).abs(),
                (position[0] - 7.0).abs(),
                (position[2] - 3.0).abs(),
                (position[2] - 7.0).abs(),
            ])
        };

        // White is only on the outer loop, yellow only on the inner loop.
        let white_distances: Vec<f32> = white
            .vertices
            .iter()
            .map(|vertex| outer_band(vertex.position))
            .collect();
        assert!(
            white_distances.iter().all(|distance| *distance <= 0.21),
            "white line is too far from the outer edge: {white_distances:?}"
        );
        assert!(
            white_distances
                .iter()
                .any(|distance| (0.04..=0.06).contains(distance)),
            "white line has no inset edge: {white_distances:?}"
        );
        assert!(
            white_distances
                .iter()
                .any(|distance| (0.18..=0.20).contains(distance)),
            "white line has no outer edge: {white_distances:?}"
        );
        for position in white.vertices.iter().map(|vertex| vertex.position) {
            assert!(
                inner_distance(position) > 0.5,
                "white vertex leaked onto the inner edge: {position:?}"
            );
        }

        let yellow_distances: Vec<f32> = yellow
            .vertices
            .iter()
            .map(|vertex| inner_band(vertex.position))
            .collect();
        assert!(
            yellow_distances.iter().all(|distance| *distance <= 0.21),
            "yellow line is too far from the inner edge: {yellow_distances:?}"
        );
        assert!(
            yellow_distances
                .iter()
                .any(|distance| (0.04..=0.06).contains(distance)),
            "yellow line has no inset edge: {yellow_distances:?}"
        );
        assert!(
            yellow_distances
                .iter()
                .any(|distance| (0.18..=0.20).contains(distance)),
            "yellow line has no outer edge: {yellow_distances:?}"
        );
        for position in yellow.vertices.iter().map(|vertex| vertex.position) {
            assert!(
                outer_distance(position) > 0.5,
                "yellow vertex leaked onto the outer edge: {position:?}"
            );
        }
    }

    /// Two adjacent flat quads: grass on x < 0 and dirt on x > 0. Both carry
    /// base-colour textures so the runtime splat path activates.
    fn terrain_test_track(width: f32, depth: f32) -> TrackVisual {
        use sim_types::{Aabb, MaterialRef};

        let texture = |name: &str, color: [u8; 4]| TextureRef {
            name: name.to_string(),
            mime: String::from("image/x-rgba8"),
            hash: [0; 32],
            width: 2,
            height: 2,
            rgba8: color.repeat(4),
        };
        let surface = |mesh_name: &str,
                       material_name: &str,
                       x0: f32,
                       x1: f32,
                       texture: u32,
                       material_index: u16| {
            let material = MaterialRef {
                name: material_name.to_string(),
                base_color: [1.0, 1.0, 1.0, 1.0],
                metallic: 0.0,
                roughness: 1.0,
                base_color_texture: Some(texture),
                outline: false,
            };
            let mesh = MeshRef {
                name: mesh_name.to_string(),
                vertex_offset: 0,
                vertex_count: 4,
                index_offset: 0,
                index_count: 6,
                material: material_index,
                bounds: Aabb {
                    min: [x0, 0.0, 0.0],
                    max: [x1, 0.0, depth],
                },
                lod: 0,
            };
            let buffers = MeshBuffers {
                positions: vec![
                    [x0, 0.0, 0.0],
                    [x1, 0.0, 0.0],
                    [x1, 0.0, depth],
                    [x0, 0.0, depth],
                ],
                normals: vec![[0.0, 1.0, 0.0]; 4],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                colors: Vec::new(),
                indices: vec![0, 1, 2, 0, 2, 3],
            };
            (mesh, material, buffers)
        };
        let (grass_mesh, grass_material, grass_buffers) =
            surface("surface_grass", "grass", -width, 0.0, 0, 0);
        let (dirt_mesh, dirt_material, dirt_buffers) =
            surface("surface_dirt", "dirt", 0.0, width, 1, 1);
        TrackVisual {
            meshes: vec![grass_mesh, dirt_mesh],
            materials: vec![grass_material, dirt_material],
            textures: vec![
                texture("grass", [40, 120, 24, 255]),
                texture("dirt", [150, 110, 60, 255]),
            ],
            mesh_buffers: vec![grass_buffers, dirt_buffers],
            instances: Vec::new(),
        }
    }

    fn terrain_test_manifest() -> AssetManifest {
        use sim_types::{AssetKind, AssetStats, EntryPoints, ENGINE_FRAME, ENGINE_UNITS};
        AssetManifest {
            magic: *b"LSIM",
            schema_version: 3,
            kind: AssetKind::Track,
            category: None,
            differential: None,
            calibration: None,
            id: String::from("terrain-test"),
            source_hash: [0; 32],
            units: ENGINE_UNITS,
            frame: ENGINE_FRAME,
            bounds: sim_types::Aabb {
                min: [-50.0, 0.0, -10.0],
                max: [50.0, 10.0, 50.0],
            },
            chunks: Vec::new(),
            entrypoints: EntryPoints {
                physics: None,
                visual: None,
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
            stats: AssetStats {
                vertices: 0,
                triangles: 0,
                materials: 0,
                textures: 0,
                draw_calls: 0,
            },
            warnings: Vec::new(),
        }
    }

    fn terrain_test_metadata() -> TrackMetadata {
        TrackMetadata {
            name: String::from("terrain-test"),
            length: 0.0,
            spawns: Vec::new(),
            start_grid: Vec::new(),
            pit_boxes: Vec::new(),
            cameras: Vec::new(),
            sectors: Vec::new(),
            surfaces: Vec::new(),
        }
    }

    fn terrain_sample(mask: &SceneTexture, plan: &ImportedTerrainBlend, x: f32, z: f32) -> u8 {
        let resolution = mask.width as f32;
        let px = (((x - plan.mask_min[0]) / plan.mask_size * resolution) as i32)
            .clamp(0, mask.width as i32 - 1) as usize;
        let py = (((z - plan.mask_min[1]) / plan.mask_size * resolution) as i32)
            .clamp(0, mask.height as i32 - 1) as usize;
        mask.rgba8[((py * mask.width as usize) + px) * 4]
    }

    #[test]
    fn terrain_mask_uses_world_bounds_and_blurs_the_seam() {
        let visual = terrain_test_track(40.0, 40.0);
        let plan = imported_terrain_blend(&visual).expect("terrain blend");
        assert_eq!(plan.dirt_texture, 1);
        assert_eq!(plan.grass_texture, 0);
        assert_eq!(plan.dirt_meshes, vec![1]);
        assert_eq!(plan.grass_meshes, vec![0]);
        assert_eq!(plan.mask_min, [-40.0, 0.0]);
        assert_eq!(plan.mask_size, 80.0);

        let mask = build_terrain_mask(&visual, &plan);
        assert_eq!(mask.width, mask.height);
        assert_eq!(mask.width, 512, "80m / 0.25m clamps to the minimum");
        assert_eq!(
            (mask.width as usize) * (mask.height as usize) * 4,
            mask.rgba8.len()
        );
        assert!(!mask.srgb, "the mask is raw linear data");

        assert!(
            terrain_sample(&mask, &plan, -20.0, 20.0) > 240,
            "far grass should be near 1"
        );
        assert!(
            terrain_sample(&mask, &plan, 20.0, 20.0) < 15,
            "far dirt should be near 0"
        );
        let seam = terrain_sample(&mask, &plan, 0.0, 20.0);
        assert!(
            (90..=165).contains(&seam),
            "shared boundary should stay intermediate, got {seam}"
        );
    }

    #[test]
    fn terrain_mask_painterly_channels_are_deterministic_and_varied() {
        let visual = terrain_test_track(40.0, 40.0);
        let plan = imported_terrain_blend(&visual).expect("terrain blend");
        let mask = build_terrain_mask(&visual, &plan);
        let repeated = build_terrain_mask(&visual, &plan);
        assert_eq!(
            mask.rgba8, repeated.rgba8,
            "painterly channels are deterministic"
        );

        let mut macro_min = u8::MAX;
        let mut macro_max = u8::MIN;
        let mut stroke_min = u8::MAX;
        let mut stroke_max = u8::MIN;
        let mut dry_min = u8::MAX;
        let mut dry_max = u8::MIN;
        let mut channels_differ = false;
        for pixel in mask.rgba8.as_chunks::<4>().0 {
            let (_, g, b, a) = (pixel[0], pixel[1], pixel[2], pixel[3]);
            macro_min = macro_min.min(g);
            macro_max = macro_max.max(g);
            stroke_min = stroke_min.min(b);
            stroke_max = stroke_max.max(b);
            dry_min = dry_min.min(a);
            dry_max = dry_max.max(a);
            if g != b || b != a || g != a {
                channels_differ = true;
            }
        }
        assert!(macro_min < macro_max, "macro noise should vary");
        assert!(stroke_min < stroke_max, "stroke signal should vary");
        assert!(dry_min < dry_max, "dry signal should vary");
        assert!(
            channels_differ,
            "G/B/A must not all be identical copies of one signal"
        );
    }

    #[test]
    fn one_sided_imported_surfaces_have_no_terrain_blend() {
        let mut visual = terrain_test_track(10.0, 10.0);
        visual.meshes.remove(0);
        visual.materials.remove(0);
        visual.mesh_buffers.remove(0);
        visual.textures.remove(0);
        assert!(imported_terrain_blend(&visual).is_none());
    }

    #[test]
    fn imported_terrain_builds_splat_meshes_not_a_transition_band() {
        let visual = terrain_test_track(40.0, 40.0);
        let manifest = terrain_test_manifest();
        let metadata = terrain_test_metadata();
        let collision = TrackCollision {
            vertices: Vec::new(),
            indices: Vec::new(),
            surface_ids: Vec::new(),
            bounds: sim_types::Aabb {
                min: [-1.0, -1.0, -1.0],
                max: [1.0, 1.0, 1.0],
            },
        };

        let scene = Scene::build(&visual, &metadata, &collision, &manifest).expect("scene builds");
        assert!(
            !scene
                .meshes
                .iter()
                .any(|mesh| mesh.name == "surface_dirt_grass_blend"),
            "the generated transition band must be gone"
        );
        let terrain: Vec<&MeshData> = scene
            .meshes
            .iter()
            .filter(|mesh| mesh.terrain_blend.is_some())
            .collect();
        assert_eq!(terrain.len(), 2, "both dirt and grass are terrain meshes");
        for mesh in terrain {
            let blend = mesh.terrain_blend.expect("terrain blend metadata");
            assert_eq!(mesh.texture, Some(1), "base texture is dirt");
            assert_eq!(blend.secondary_texture, 0, "secondary texture is grass");
            assert_eq!(blend.mask_size, 80.0);
            assert_eq!(blend.mask_min, [-40.0, 0.0]);
            let mask = &scene.textures[blend.mask_texture];
            assert!(!mask.srgb);
            assert_eq!(mask.width, mask.height);
        }
    }

    #[test]
    fn racing_line_mesh_is_translucent_and_shadowless() {
        let mut visual = terrain_test_track(10.0, 10.0);
        visual.meshes[0].name = String::from("racing_line");
        visual.materials[0].name = String::from("racing_line");
        let collision = TrackCollision {
            vertices: Vec::new(),
            indices: Vec::new(),
            surface_ids: Vec::new(),
            bounds: sim_types::Aabb {
                min: [-10.0, -1.0, -10.0],
                max: [10.0, 1.0, 10.0],
            },
        };
        let scene = Scene::build(
            &visual,
            &terrain_test_metadata(),
            &collision,
            &terrain_test_manifest(),
        )
        .expect("scene builds");

        let racing = scene
            .meshes
            .iter()
            .find(|mesh| mesh.name == "racing_line")
            .expect("racing line mesh");
        assert!(racing.racing_line);
        assert!((racing.alpha - RACING_LINE_ALPHA).abs() < f32::EPSILON);
        assert!(!racing.casts_static_shadow);
        assert!(!racing.casts_dynamic_shadow);

        let other = scene
            .meshes
            .iter()
            .find(|mesh| mesh.name == "surface_dirt")
            .expect("other mesh");
        assert!(!other.racing_line);
        assert_eq!(other.alpha, 1.0);
    }

    fn add_synthetic_tree_placements(visual: &mut TrackVisual) {
        use sim_types::{Aabb, MaterialRef};

        let trees = [
            ([5.0, 1.0, 4.0], 0.25, 3.0, 7.0, 1.0),
            ([-6.0, 0.5, -3.0], -0.75, 2.5, 6.0, 3.0),
        ];
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut colors = Vec::new();
        let mut indices = Vec::new();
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
        let material = visual.materials.len() as u16;
        visual.materials.push(MaterialRef {
            name: "tree_placements".to_string(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            base_color_texture: None,
            outline: false,
        });
        visual.meshes.push(MeshRef {
            name: "tree_placements".to_string(),
            vertex_offset: 0,
            vertex_count: positions.len() as u32,
            index_offset: 0,
            index_count: indices.len() as u32,
            material,
            bounds: Aabb {
                min: [-6.0, 0.5, -3.0],
                max: [5.0, 1.0, 4.0],
            },
            lod: 0,
        });
        visual.mesh_buffers.push(MeshBuffers {
            positions,
            normals,
            uvs,
            colors,
            indices,
        });
    }

    #[test]
    fn authored_tree_placements_build_mass_cards_and_are_not_drawable() {
        let metadata = terrain_test_metadata();
        let collision = TrackCollision {
            vertices: Vec::new(),
            indices: Vec::new(),
            surface_ids: Vec::new(),
            bounds: sim_types::Aabb {
                min: [-50.0, 0.0, -10.0],
                max: [50.0, 10.0, 50.0],
            },
        };
        let manifest = terrain_test_manifest();
        let baseline_visual = terrain_test_track(40.0, 40.0);
        let baseline = Scene::build(&baseline_visual, &metadata, &collision, &manifest)
            .expect("baseline scene");

        let mut visual = terrain_test_track(40.0, 40.0);
        add_synthetic_tree_placements(&mut visual);
        let scene = Scene::build(&visual, &metadata, &collision, &manifest).expect("scene");

        assert!(
            !scene
                .meshes
                .iter()
                .any(|mesh| mesh.name == "tree_placements"),
            "synthetic placements mesh must not be drawn"
        );
        assert_eq!(
            scene.stats.vertices, baseline.stats.vertices,
            "tree_placements must not count in scene stats"
        );
        assert_eq!(scene.stats.triangles, baseline.stats.triangles);
        assert_eq!(scene.stats.draw_calls, baseline.stats.draw_calls);
        assert_eq!(scene.stats.textures, baseline.stats.textures + 1);

        let mass = scene
            .mass_foliage
            .as_ref()
            .expect("authored mass foliage attached");
        assert_eq!(mass.authored_trees, 2);
        assert_eq!(mass.tree_instances.len(), 4, "two cards per authored tree");
        assert_eq!(mass.tree_layer_ends, vec![4], "one authored layer");
        assert!(mass.legacy_tree_instances.is_empty());
        assert!(mass.legacy_tree_layer_ends.is_empty());
        assert!(mass.bush_instances.is_empty());
        assert!(mass.bush_layer_ends.is_empty());
        assert!(mass.texture < scene.textures.len());
        assert_eq!(
            (scene.textures[mass.texture].width * scene.textures[mass.texture].height * 4) as usize,
            scene.textures[mass.texture].rgba8.len()
        );
        // No procedural tree generation: the exact authored yaws/variants and
        // cards are the only conifer instances.
        for (tree, (base, yaw, width, height, variant)) in [
            ([5.0, 1.0, 4.0], 0.25, 3.0, 7.0, 1.0),
            ([-6.0, 0.5, -3.0], -0.75, 2.5, 6.0, 3.0),
        ]
        .into_iter()
        .enumerate()
        {
            let card0 = &mass.tree_instances[tree * 2];
            let card1 = &mass.tree_instances[tree * 2 + 1];
            assert_eq!(card0.center, card1.center);
            assert!((card0.center[0] - base[0]).abs() < 1e-5);
            assert!((card0.center[2] - base[2]).abs() < 1e-5);
            let expected_y = base[1] + height * 0.5 - height * 0.09;
            assert!((card0.center[1] - expected_y).abs() < 1e-5);
            assert_eq!(card0.shape[0], width);
            assert_eq!(card0.shape[1], height);
            assert_eq!(card0.shape[2], yaw);
            assert_eq!(card1.shape[2], yaw + std::f32::consts::FRAC_PI_2);
            assert_eq!(card0.tint[0], yaw);
            assert_eq!(card1.tint[0], yaw);
            assert_eq!(card0.tint[1], 0.0);
            assert_eq!(card1.tint[1], 1.0);
            assert_eq!(card0.tint[3], variant);
            assert_eq!(card1.tint[3], variant);
            assert_eq!(card0.tint[2], 0.0);
            assert_eq!(card1.tint[2], 0.0);
        }

        let debug: serde_json::Value = serde_json::from_str(&scene.debug_info).expect("debug json");
        assert_eq!(debug["treeMode"], serde_json::json!("authored"));
        assert_eq!(debug["authoredTrees"], serde_json::json!(2));
        assert!(debug["meshes"]
            .as_array()
            .expect("mesh list")
            .iter()
            .all(|mesh| mesh["name"] != serde_json::json!("tree_placements")));
    }
}
