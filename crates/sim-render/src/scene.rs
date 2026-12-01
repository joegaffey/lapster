use std::collections::HashMap;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use serde_json::json;
use sim_types::{
    AssetManifest, CarVisual, MeshBuffers, MeshRef, TextureRef, TrackCollision, TrackMetadata,
    TrackVisual,
};

use crate::camera::Camera;

const BACKGROUND_TERRAIN_COLOR: [f32; 3] = [0.12, 0.16, 0.22];

/// Default track blend mode: soft (smoothstep) at the dirt/grass edge.
pub const DEFAULT_TRACK_BLEND: f32 = 2.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub uv: [f32; 2],
    pub wind: [f32; 2],
    /// Per-vertex dither coverage. Defaults to 1.0 for every existing
    /// constructor, so meshes stay fully opaque and never dither. The imported
    /// dirt/grass transition band uses it as a screen-door coverage threshold:
    /// 1.0 stays opaque and 0.0 dithers away completely.
    pub fade: f32,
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
    /// Runtime-only track material blend flag. Never serialized; `None` means
    /// the mesh does not use the tarmac/shoulder/grass blend.
    pub track_blend: Option<f32>,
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

#[derive(Debug, Clone)]
pub struct CarRig {
    pub body_mesh_index: usize,
    pub body_local: Mat4,
    pub extra_body_meshes: Vec<usize>,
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
        Self::build_internal(visual, metadata, collision, manifest, false)
    }

    pub fn build_style_spike(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
    ) -> Result<Scene, String> {
        Self::build_internal(visual, metadata, collision, manifest, true)
    }

    pub fn build_style_spike_with_car(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
        car_visual: &CarVisual,
    ) -> Result<Scene, String> {
        let mut scene = Self::build_internal(visual, metadata, collision, manifest, true)?;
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
        )?;
        scene.style_car_transform = Some(transform);
        scene.style_car_bounds = Some(built.bounds);
        scene.car_rig = Some(built.rig.clone());
        scene.car_rigs.push(built.rig);
        scene.wheels = built.wheels;
        Ok(scene)
    }

    fn build_internal(
        visual: &TrackVisual,
        metadata: &TrackMetadata,
        collision: &TrackCollision,
        manifest: &AssetManifest,
        style_spike: bool,
    ) -> Result<Scene, String> {
        if visual.meshes.len() != visual.mesh_buffers.len() {
            return Err(format!(
                "track visual has {} mesh refs but {} mesh buffers",
                visual.meshes.len(),
                visual.mesh_buffers.len()
            ));
        }

        let mut textures = visual
            .textures
            .iter()
            .map(scene_texture)
            .collect::<Result<Vec<_>, _>>()?;
        let mut meshes = Vec::with_capacity(visual.meshes.len());
        let mut stats = SceneStats {
            vertices: 0,
            triangles: 0,
            draw_calls: 0,
            textures: textures.len() as u32,
            collision_triangles: (collision.indices.len() / 3) as u32,
        };

        for (mesh_ref, buffers) in visual.meshes.iter().zip(visual.mesh_buffers.iter()) {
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
            let texture = if is_grass { None } else { material_texture };
            let grass_texture = if is_grass { material_texture } else { None };
            let outline = material.map(|material| material.outline).unwrap_or(false);
            let mut vertices = build_vertices(buffers, color);
            if is_background_terrain {
                for vertex in &mut vertices {
                    vertex.color = BACKGROUND_TERRAIN_COLOR;
                }
            } else if is_grass {
                for vertex in &mut vertices {
                    vertex.color = crate::grass::GRASS_GROUND_COLOR;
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
                alpha: material
                    .map(|material| material.base_color[3])
                    .unwrap_or(1.0),
                emissive: [0.0; 3],
                casts_static_shadow: true,
                casts_dynamic_shadow: is_tree_card,
                is_decal: false,
                foliage: is_tree_card,
                billboard: is_tree_card,
                track_blend,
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

        // Imported tracks model dirt and grass as separate meshes, so the
        // shader dirt/grass blend (which only sees one ribbon) cannot soften
        // their shared boundary. Add a narrow vertex-colour band along that
        // shared boundary only; asphalt/dirt edges stay untouched.
        if let Some(transition) = imported_surface_transition_mesh(visual) {
            stats.vertices += transition.vertices.len() as u32;
            stats.triangles += (transition.indices.len() / 3) as u32;
            stats.draw_calls += 1;
            meshes.push(transition);
        }

        stats.textures = textures.len() as u32;

        let mut vegetation = None;
        let mut mass_foliage = None;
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
        }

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
            "meshes": visual.meshes.iter().map(|mesh| json!({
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
                fade: 1.0,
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
        track_blend: None,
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
            fade: 1.0,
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
            fade: 1.0,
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
        track_blend: None,
    }
}

const IMPORTED_SURFACE_TRANSITION_HALF_WIDTH: f32 = 0.55;
const IMPORTED_SURFACE_TRANSITION_LIFT: f32 = 0.03;
/// The band is opaque and renders through the normal mesh pass. Its outer
/// edges use per-vertex dither coverage instead of alpha blending.
const IMPORTED_SURFACE_TRANSITION_ALPHA: f32 = 1.0;
/// Lateral dither coverage samples from the grass edge (0.0) through the
/// opaque centre (1.0) to the dirt edge (0.0). Five columns keep the
/// screen-door ramp readable while preserving the grass-to-dirt colour
/// gradient across the band.
const IMPORTED_SURFACE_TRANSITION_FADE: [f32; 5] = [0.0, 0.75, 1.0, 0.75, 0.0];
/// Linear blend tints for imported surfaces. These approximate the *rendered*
/// tan dirt and green grass so the transition reads as a soft blend instead of
/// a dark strip. They are deliberately independent of
/// `grass::GRASS_GROUND_COLOR`, which stays the darker colour used for actual
/// grass meshes.
const IMPORTED_DIRT_BLEND_COLOR: [f32; 3] = [0.30, 0.22, 0.12];
const IMPORTED_GRASS_BLEND_COLOR: [f32; 3] = [0.16, 0.28, 0.08];

#[derive(Debug, Clone, Copy)]
struct SurfaceEdge {
    a: Vec3,
    b: Vec3,
    centroid: Vec3,
    normal: Vec3,
    color: [f32; 3],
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

fn imported_dirt_blend_color(visual: &TrackVisual, mesh: &MeshRef) -> [f32; 3] {
    let color = material_color(visual, mesh.material as usize);
    // Imported dirt usually carries a white base colour with a brown texture.
    // A white band would read worse than the seam, so fall back to a tint that
    // matches the sampled dirt texture.
    if color.iter().all(|channel| *channel >= 0.98) {
        IMPORTED_DIRT_BLEND_COLOR
    } else {
        color
    }
}

/// Collect the triangle edges of one surface mesh in a shared welded space, so
/// edges from different meshes compare by position rather than vertex index.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn collect_surface_edges(
    buffers: &MeshBuffers,
    welded: &mut Vec<Vec3>,
    weld_map: &mut HashMap<[i64; 3], u32>,
    color: [f32; 3],
) -> HashMap<(u32, u32), SurfaceEdge> {
    let mut edges = HashMap::new();
    if buffers.indices.len() < 3 {
        return edges;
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
        let normal = if normal.y < 0.0 { -normal } else { normal };
        let centroid = (a + b + c) / 3.0;
        for (from, to) in [(ia, ib), (ib, ic), (ic, ia)] {
            let key = if from < to { (from, to) } else { (to, from) };
            edges.entry(key).or_insert(SurfaceEdge {
                a: welded[key.0 as usize],
                b: welded[key.1 as usize],
                centroid,
                normal,
                color,
            });
        }
    }
    edges
}

/// Build a narrow vertex-coloured band along every edge shared by a `dirt`
/// mesh and a `grass` mesh. Asphalt/dirt edges are never shared with grass, so
/// the hard tarmac/dirt cut is untouched. Returns `None` when no such boundary
/// exists (e.g. a single blended ribbon or an asphalt/dirt-only track).
fn imported_surface_transition_mesh(visual: &TrackVisual) -> Option<MeshData> {
    let mut welded: Vec<Vec3> = Vec::new();
    let mut weld_map: HashMap<[i64; 3], u32> = HashMap::new();
    let mut dirt: HashMap<(u32, u32), SurfaceEdge> = HashMap::new();
    let mut grass: HashMap<(u32, u32), SurfaceEdge> = HashMap::new();

    for (mesh, buffers) in visual.meshes.iter().zip(visual.mesh_buffers.iter()) {
        if buffers.indices.len() < 3 {
            continue;
        }
        let is_background_terrain = mesh.name.to_ascii_lowercase().contains("0grassext");
        let is_dirt = surface_matches(visual, mesh, "dirt");
        let is_grass = !is_background_terrain && surface_matches(visual, mesh, "grass");
        if is_dirt == is_grass {
            continue;
        }
        let color = if is_grass {
            IMPORTED_GRASS_BLEND_COLOR
        } else {
            imported_dirt_blend_color(visual, mesh)
        };
        let edges = collect_surface_edges(buffers, &mut welded, &mut weld_map, color);
        if is_dirt {
            dirt.extend(edges.iter().map(|(key, edge)| (*key, *edge)));
        } else {
            grass.extend(edges.iter().map(|(key, edge)| (*key, *edge)));
        }
    }

    if dirt.is_empty() || grass.is_empty() {
        return None;
    }

    // Deterministic boundary ordering so the generated geometry is stable.
    let mut shared: Vec<(u32, u32)> = dirt
        .keys()
        .filter(|key| grass.contains_key(key))
        .copied()
        .collect();
    shared.sort_unstable();
    if shared.is_empty() {
        return None;
    }

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for key in shared {
        let dirt_edge = dirt[&key];
        let grass_edge = grass[&key];
        let midpoint = (dirt_edge.a + dirt_edge.b) * 0.5;
        let along = dirt_edge.b - dirt_edge.a;
        if along.length_squared() < 1e-8 {
            continue;
        }
        let along = along.normalize();
        let mut side = dirt_edge.centroid - midpoint;
        side -= along * side.dot(along);
        if side.length_squared() < 1e-8 {
            continue;
        }
        let side = side.normalize();
        // The dirt and grass triangles must sit on opposite sides of the edge,
        // otherwise the edge is not a real surface transition.
        if side.dot(grass_edge.centroid - midpoint) >= 0.0 {
            continue;
        }
        let normal = dirt_edge.normal + grass_edge.normal;
        let normal = if normal.length_squared() < 1e-8 {
            Vec3::Y
        } else {
            normal.normalize()
        };
        let lift = normal * IMPORTED_SURFACE_TRANSITION_LIFT;
        let normal_array = normal.to_array();
        let base = vertices.len() as u32;
        let columns = IMPORTED_SURFACE_TRANSITION_FADE.len();
        let last_column = (columns - 1) as f32;
        for (column, fade) in IMPORTED_SURFACE_TRANSITION_FADE.iter().enumerate() {
            let t = column as f32 / last_column;
            let offset = side * ((t * 2.0 - 1.0) * IMPORTED_SURFACE_TRANSITION_HALF_WIDTH);
            let color = [
                grass_edge.color[0] + (dirt_edge.color[0] - grass_edge.color[0]) * t,
                grass_edge.color[1] + (dirt_edge.color[1] - grass_edge.color[1]) * t,
                grass_edge.color[2] + (dirt_edge.color[2] - grass_edge.color[2]) * t,
            ];
            for point in [dirt_edge.a, dirt_edge.b] {
                vertices.push(MeshVertex {
                    position: (point + offset + lift).to_array(),
                    normal: normal_array,
                    color,
                    uv: [0.0, 0.0],
                    wind: [0.0, 0.0],
                    fade: *fade,
                });
            }
        }
        for column in 0..columns - 1 {
            let first = base + (column as u32) * 2;
            indices.extend_from_slice(&[
                first,
                first + 1,
                first + 2,
                first + 1,
                first + 3,
                first + 2,
            ]);
        }
    }

    if indices.is_empty() {
        return None;
    }

    Some(MeshData {
        name: String::from("surface_dirt_grass_blend"),
        vertices,
        indices,
        model: Mat4::IDENTITY,
        texture: None,
        grass_texture: None,
        outline: None,
        alpha: IMPORTED_SURFACE_TRANSITION_ALPHA,
        emissive: [0.0; 3],
        casts_static_shadow: false,
        casts_dynamic_shadow: false,
        is_decal: false,
        foliage: false,
        billboard: false,
        track_blend: None,
    })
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

    /// Build a flat test track from `(mesh name, material name, x0, x1)`
    /// quads that all span z = 0..1, so neighbouring quads share an edge.
    fn surface_test_track(surfaces: &[(&str, &str, f32, f32)]) -> TrackVisual {
        use sim_types::{Aabb, MaterialRef};

        let mut meshes = Vec::new();
        let mut materials = Vec::new();
        let mut buffers = Vec::new();
        for (mesh_name, material_name, x0, x1) in surfaces {
            let material = materials.len();
            materials.push(MaterialRef {
                name: (*material_name).to_string(),
                base_color: [1.0, 1.0, 1.0, 1.0],
                metallic: 0.0,
                roughness: 1.0,
                base_color_texture: None,
                outline: false,
            });
            meshes.push(MeshRef {
                name: (*mesh_name).to_string(),
                vertex_offset: 0,
                vertex_count: 4,
                index_offset: 0,
                index_count: 6,
                material: material as u16,
                bounds: Aabb {
                    min: [*x0, 0.0, 0.0],
                    max: [*x1, 0.0, 1.0],
                },
                lod: 0,
            });
            buffers.push(MeshBuffers {
                positions: vec![
                    [*x0, 0.0, 0.0],
                    [*x1, 0.0, 0.0],
                    [*x1, 0.0, 1.0],
                    [*x0, 0.0, 1.0],
                ],
                normals: vec![[0.0, 1.0, 0.0]; 4],
                uvs: vec![[0.0, 0.0]; 4],
                colors: Vec::new(),
                indices: vec![0, 1, 2, 0, 2, 3],
            });
        }
        TrackVisual {
            meshes,
            materials,
            textures: Vec::new(),
            mesh_buffers: buffers,
            instances: Vec::new(),
        }
    }

    fn color_close(left: [f32; 3], right: [f32; 3]) -> bool {
        left.iter()
            .zip(right)
            .all(|(left, right)| (left - right).abs() < 1e-6)
    }

    #[test]
    fn imported_dirt_grass_boundary_builds_dithered_band() {
        let visual = surface_test_track(&[
            ("surface_dirt", "dirt", 0.0, 1.0),
            ("surface_grass", "grass", -1.0, 0.0),
        ]);

        let blend = imported_surface_transition_mesh(&visual).expect("dirt/grass transition mesh");
        assert_eq!(blend.name, "surface_dirt_grass_blend");
        assert_eq!(
            blend.vertices.len(),
            IMPORTED_SURFACE_TRANSITION_FADE.len() * 2
        );
        assert_eq!(
            blend.indices.len(),
            (IMPORTED_SURFACE_TRANSITION_FADE.len() - 1) * 6
        );
        assert_eq!(
            blend.alpha, 1.0,
            "band must use the opaque mesh pass and dither via fade"
        );
        assert!(blend.texture.is_none());
        assert!(blend.grass_texture.is_none());
        assert!(!blend.casts_static_shadow);
        assert!(!blend.casts_dynamic_shadow);
        assert!(blend.track_blend.is_none());

        let min_x = blend
            .vertices
            .iter()
            .map(|vertex| vertex.position[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = blend
            .vertices
            .iter()
            .map(|vertex| vertex.position[0])
            .fold(f32::NEG_INFINITY, f32::max);
        let width = max_x - min_x;
        assert!((1.05..=1.15).contains(&width), "blend width {width}");
        assert!(blend.vertices.iter().all(|vertex| vertex.position[1] > 0.0));

        // Both outer edges dither to zero coverage so the dirt/grass textures
        // underneath show through instead of the band ending in a visible
        // stripe.
        let dithered: Vec<&MeshVertex> = blend
            .vertices
            .iter()
            .filter(|vertex| vertex.fade == 0.0)
            .collect();
        assert_eq!(dithered.len(), 4);
        assert!(dithered.iter().all(|vertex| {
            (vertex.position[0].abs() - IMPORTED_SURFACE_TRANSITION_HALF_WIDTH).abs() < 1e-4
        }));
        assert_eq!(
            dithered
                .iter()
                .filter(|vertex| vertex.position[0] < 0.0)
                .count(),
            2
        );
        assert_eq!(
            dithered
                .iter()
                .filter(|vertex| vertex.position[0] > 0.0)
                .count(),
            2
        );

        // The centre of the band stays fully opaque.
        let opaque: Vec<&MeshVertex> = blend
            .vertices
            .iter()
            .filter(|vertex| vertex.fade >= 0.999)
            .collect();
        assert_eq!(opaque.len(), 2);
        assert!(opaque.iter().all(|vertex| vertex.position[0].abs() < 1e-4));

        // The inner columns keep partial coverage for the screen-door dither.
        let partial: Vec<&MeshVertex> = blend
            .vertices
            .iter()
            .filter(|vertex| vertex.fade > 0.0 && vertex.fade < 0.999)
            .collect();
        assert_eq!(partial.len(), 4);
        assert!(partial
            .iter()
            .all(|vertex| (vertex.fade - 0.75).abs() < f32::EPSILON));

        // The dirt-to-grass colour gradient is preserved across the band.
        for vertex in &dithered {
            if vertex.position[0] < 0.0 {
                assert_eq!(vertex.color, IMPORTED_GRASS_BLEND_COLOR);
            } else {
                assert_eq!(vertex.color, IMPORTED_DIRT_BLEND_COLOR);
            }
        }
        let midpoint = [
            (IMPORTED_GRASS_BLEND_COLOR[0] + IMPORTED_DIRT_BLEND_COLOR[0]) * 0.5,
            (IMPORTED_GRASS_BLEND_COLOR[1] + IMPORTED_DIRT_BLEND_COLOR[1]) * 0.5,
            (IMPORTED_GRASS_BLEND_COLOR[2] + IMPORTED_DIRT_BLEND_COLOR[2]) * 0.5,
        ];
        assert!(opaque
            .iter()
            .all(|vertex| color_close(vertex.color, midpoint)));
    }

    #[test]
    fn mesh_vertices_default_to_opaque_fade() {
        let buffers = MeshBuffers {
            positions: vec![[0.0, 0.0, 0.0]],
            normals: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
        };
        let vertices = build_vertices(&buffers, [1.0, 1.0, 1.0]);
        assert_eq!(vertices.len(), 1);
        assert_eq!(vertices[0].fade, 1.0);
    }

    #[test]
    fn imported_asphalt_dirt_boundary_has_no_blend_band() {
        let visual = surface_test_track(&[
            ("surface_asphalt", "asphalt", -1.0, 0.0),
            ("surface_dirt", "dirt", 0.0, 1.0),
        ]);
        assert!(imported_surface_transition_mesh(&visual).is_none());
    }

    #[test]
    fn imported_transition_skips_asphalt_dirt_boundary() {
        let visual = surface_test_track(&[
            ("surface_asphalt", "asphalt", -2.0, -1.0),
            ("surface_dirt", "dirt", -1.0, 0.0),
            ("surface_grass", "grass", 0.0, 1.0),
        ]);
        let blend = imported_surface_transition_mesh(&visual).expect("dirt/grass transition mesh");
        // Only the dirt/grass edge at x = 0 contributes; the asphalt/dirt edge
        // at x = -1 must stay a hard cut. The band is centred on x = 0 and
        // never reaches the asphalt/dirt boundary.
        assert_eq!(
            blend.vertices.len(),
            IMPORTED_SURFACE_TRANSITION_FADE.len() * 2
        );
        assert!(
            blend.vertices.iter().all(|vertex| {
                vertex.position[0] >= -IMPORTED_SURFACE_TRANSITION_HALF_WIDTH - 0.01
                    && vertex.position[0] <= IMPORTED_SURFACE_TRANSITION_HALF_WIDTH + 0.01
            }),
            "blend leaked toward the asphalt/dirt edge: {:?}",
            blend
                .vertices
                .iter()
                .map(|vertex| vertex.position)
                .collect::<Vec<_>>()
        );
    }
}
