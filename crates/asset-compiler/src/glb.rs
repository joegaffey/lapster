use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use glam::{Mat3, Mat4, Quat, Vec3};
use gltf::image::Format;
use gltf::material::AlphaMode;
use gltf::texture::WrappingMode;
use image::imageops::FilterType;
use sha2::{Digest, Sha256};
use sim_types::{
    Aabb, AeroSpec, BrakeSpec, CarCalibration, CarPhysics, CarVisual, DriveLayout, EngineSpec,
    MaterialRef, MeshBuffers, MeshRef, NodeTransform, PacejkaCoefficients, SteeringSpec,
    SteeringWheelCalibration, SuspensionSpec, TextureRef, TireSpec, TorquePoint, WheelPhysics,
    WheelVisual,
};

use crate::mesh::{bounds, merge_bounds};

const BODY_PAINT: [f32; 3] = [0.42, 0.015, 0.015];
const IMPORTED_GLASS_COLOR: [f32; 3] = [0.035, 0.045, 0.055];
/// Clear headlight lens covers routed into `body_glass` are tinted so they read
/// as clear/light lenses instead of dark grey window glass.
const HEADLIGHT_LENS_GLASS_COLOR: [f32; 3] = [0.35, 0.38, 0.40];
/// Blank `_mm_windows` taillight lens covers are opaque red lamp surfaces
/// routed into `body_lens`. This colour qualifies the renderer's
/// `split_rear_lights` red/orange brake-light classification
/// (r > 0.12, r > 1.5g, g > 1.1b, g < 0.35).
const TAILLIGHT_LENS_LIGHT_COLOR: [f32; 3] = [0.45, 0.04, 0.02];

/// Non-standard glass source materials (bright, textured, or transmission
/// windows such as Mercedes `Material.005`) are baked with the standard dark
/// glass vertex colour; already-dark source glass keeps its existing colours.
fn standard_glass_vertex_color(material: &gltf::Material<'_>) -> Option<[f32; 3]> {
    let pbr = material.pbr_metallic_roughness();
    let base = pbr.base_color_factor();
    let brightest = base[0].max(base[1]).max(base[2]);
    if brightest > 0.35 || pbr.base_color_texture().is_some() {
        Some(IMPORTED_GLASS_COLOR)
    } else {
        None
    }
}

pub struct ImportedCar {
    pub physics: CarPhysics,
    pub visual: CarVisual,
    pub bounds: Aabb,
    pub warnings: Vec<String>,
}

/// Effective glTF base-colour texture mapping for a primitive. `uv_set` honours
/// `textureInfo.texCoord`, and any `KHR_texture_transform` offset/rotation/scale
/// is baked into the UVs (and texCoord override) so both texture-backed and
/// vertex-colour sampling preserve the source mapping.
#[derive(Clone, Copy, Debug)]
struct TextureMapping {
    image: Option<usize>,
    uv_set: u32,
    offset: [f32; 2],
    rotation: f32,
    scale: [f32; 2],
    wrap_s: WrappingMode,
    wrap_t: WrappingMode,
}

impl Default for TextureMapping {
    fn default() -> Self {
        Self {
            image: None,
            uv_set: 0,
            offset: [0.0; 2],
            rotation: 0.0,
            scale: [1.0; 2],
            wrap_s: WrappingMode::Repeat,
            wrap_t: WrappingMode::Repeat,
        }
    }
}

impl TextureMapping {
    fn from_material(material: &gltf::Material<'_>) -> Self {
        let Some(info) = material.pbr_metallic_roughness().base_color_texture() else {
            return Self::default();
        };
        let texture = info.texture();
        let sampler = texture.sampler();
        let mut mapping = Self {
            image: Some(texture.source().index()),
            uv_set: info.tex_coord(),
            wrap_s: sampler.wrap_s(),
            wrap_t: sampler.wrap_t(),
            ..Self::default()
        };
        if let Some(transform) = info.texture_transform() {
            if let Some(uv_set) = transform.tex_coord() {
                mapping.uv_set = uv_set;
            }
            mapping.offset = transform.offset();
            mapping.rotation = transform.rotation();
            mapping.scale = transform.scale();
        }
        mapping
    }

    fn from_primitive(primitive: &gltf::Primitive<'_>) -> Self {
        Self::from_material(&primitive.material())
    }

    /// Apply KHR_texture_transform to a source UV:
    /// `uv' = rotation * (scale * uv) + offset`.
    fn transform_uv(&self, uv: [f32; 2]) -> [f32; 2] {
        let u = uv[0] * self.scale[0];
        let v = uv[1] * self.scale[1];
        let (sin, cos) = self.rotation.sin_cos();
        [
            cos * u - sin * v + self.offset[0],
            sin * u + cos * v + self.offset[1],
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WheelUvSource {
    image: usize,
    wrap_s: WrappingMode,
    wrap_t: WrappingMode,
    /// Opaque source materials ignore any low alpha embedded in the texture
    /// RGBA so the renderer's alpha cutoff does not discard wheel pixels.
    opaque: bool,
}

const WHEEL_TILE_MAX_DIM: u32 = 512;
const WHEEL_CELL_MAX_INNER_DIM: u32 = 1024;
const WHEEL_ATLAS_PAD: u32 = 2;
const WHEEL_WHITE_PATCH: u32 = 8;

#[derive(Clone, Copy, Debug)]
struct WheelAxisPlan {
    start: i32,
    copies: u32,
}

fn wheel_axis_plan(min: f32, max: f32, wrap: WrappingMode) -> WheelAxisPlan {
    if !min.is_finite() || !max.is_finite() {
        return WheelAxisPlan {
            start: 0,
            copies: 1,
        };
    }
    let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
    match wrap {
        WrappingMode::ClampToEdge => WheelAxisPlan {
            start: 0,
            copies: 1,
        },
        WrappingMode::Repeat => {
            let start = lo.floor() as i64;
            let end = hi.ceil() as i64;
            WheelAxisPlan {
                start: start.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                copies: (end - start).clamp(1, 64) as u32,
            }
        }
        WrappingMode::MirroredRepeat => {
            let start = ((lo / 2.0).floor() * 2.0) as i64;
            let end = ((hi / 2.0).ceil() * 2.0) as i64;
            WheelAxisPlan {
                start: start.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                copies: (end - start).clamp(2, 64) as u32,
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct WheelTilePlan {
    key: WheelUvSource,
    start_x: i32,
    copies_x: u32,
    start_y: i32,
    copies_y: u32,
    base_width: u32,
    base_height: u32,
    cell_x: u32,
    cell_y: u32,
    cell_width: u32,
    cell_height: u32,
}

impl WheelTilePlan {
    fn inner_x(self) -> u32 {
        self.cell_x + WHEEL_ATLAS_PAD
    }

    fn inner_y(self) -> u32 {
        self.cell_y + WHEEL_ATLAS_PAD
    }

    fn inner_width(self) -> u32 {
        self.base_width * self.copies_x
    }

    fn inner_height(self) -> u32 {
        self.base_height * self.copies_y
    }

    fn map_uv(self, uv: [f32; 2], atlas_width: u32, atlas_height: u32) -> [f32; 2] {
        let map_axis = |coord: f32,
                        wrap: WrappingMode,
                        start: i32,
                        copies: u32,
                        inner_start: u32,
                        extent: u32,
                        atlas_dim: u32| {
            let local = match wrap {
                WrappingMode::ClampToEdge => coord.clamp(0.0, 1.0),
                WrappingMode::Repeat | WrappingMode::MirroredRepeat => {
                    ((coord - start as f32) / copies.max(1) as f32).clamp(0.0, 1.0)
                }
            };
            (inner_start as f32 + local * extent as f32) / atlas_dim.max(1) as f32
        };
        [
            map_axis(
                uv[0],
                self.key.wrap_s,
                self.start_x,
                self.copies_x,
                self.inner_x(),
                self.inner_width(),
                atlas_width,
            ),
            map_axis(
                uv[1],
                self.key.wrap_t,
                self.start_y,
                self.copies_y,
                self.inner_y(),
                self.inner_height(),
                atlas_height,
            ),
        ]
    }
}

struct WheelTileSpec {
    key: WheelUvSource,
    min: [f32; 2],
    max: [f32; 2],
}

impl WheelTileSpec {
    fn include(&mut self, uv: [f32; 2]) {
        for axis in 0..2 {
            self.min[axis] = self.min[axis].min(uv[axis]);
            self.max[axis] = self.max[axis].max(uv[axis]);
        }
    }
}

struct WheelMeshData {
    mesh: MeshBuffers,
    uv_sources: Vec<Option<WheelUvSource>>,
    /// Colours used when the wheel mesh samples a baked texture: source
    /// base-colour factors for textured primitives, sampled factor colours for
    /// untextured ones.
    textured_colors: Vec<[f32; 3]>,
}

impl WheelMeshData {
    fn new() -> Self {
        Self {
            mesh: empty_mesh(),
            uv_sources: Vec::new(),
            textured_colors: Vec::new(),
        }
    }

    fn append_wheel_primitive(
        &mut self,
        primitive: &gltf::Primitive<'_>,
        buffers: &[gltf::buffer::Data],
        images: &[gltf::image::Data],
        matrix: Mat4,
        center: Vec3,
    ) -> Result<()> {
        let mapping = TextureMapping::from_primitive(primitive);
        let factor = primitive
            .material()
            .pbr_metallic_roughness()
            .base_color_factor();
        let factor_color = [factor[0], factor[1], factor[2]];
        let vertex_colors = read_vertex_colors(primitive, buffers);
        let start = self.mesh.positions.len();
        append_primitive(
            &mut self.mesh,
            primitive,
            buffers,
            images,
            matrix,
            Some(center),
            None,
        )?;
        let end = self.mesh.positions.len();
        let opaque = primitive.material().alpha_mode() == AlphaMode::Opaque;
        let source = mapping.image.map(|image| WheelUvSource {
            image,
            wrap_s: mapping.wrap_s,
            wrap_t: mapping.wrap_t,
            opaque,
        });
        for index in start..end {
            self.uv_sources.push(source);
            let color = if source.is_some() {
                let vertex = vertex_colors
                    .get(index - start)
                    .copied()
                    .unwrap_or([1.0; 3]);
                [
                    factor_color[0] * vertex[0],
                    factor_color[1] * vertex[1],
                    factor_color[2] * vertex[2],
                ]
            } else {
                self.mesh.colors[index]
            };
            self.textured_colors.push(color);
        }
        Ok(())
    }

    fn append_mesh(&mut self, input: &WheelMeshData) {
        append_mesh(&mut self.mesh, &input.mesh);
        self.uv_sources.extend_from_slice(&input.uv_sources);
        self.textured_colors
            .extend_from_slice(&input.textured_colors);
    }
}

struct WheelImport {
    source_name: String,
    data: WheelMeshData,
    center: Vec3,
}

struct WheelPart {
    source_name: String,
    data: WheelMeshData,
    center: Vec3,
}

struct BodyGroup {
    key: Option<usize>,
    image: Option<usize>,
    mesh: MeshBuffers,
}

struct LightsGroup {
    image: Option<usize>,
    mesh: MeshBuffers,
}

struct LensGroup {
    image: Option<usize>,
    mesh: MeshBuffers,
}

fn is_wheel_assembly_part(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    !upper.contains("WHEEL")
        && !is_steering_wheel_node(name)
        && (upper.contains("TYRE") || upper.contains("ROTOR"))
}

/// Some Blender exports (e.g. the Lotus 3-Eleven) store a full rim + tyre +
/// rotor corner assembly on a node named `ROTOR`, but the mesh still carries
/// the `_mm_wheel` material. Recognize such a node as a road wheel.
fn mesh_has_wheel_material(mesh: &gltf::Mesh<'_>) -> bool {
    mesh.primitives().any(|primitive| {
        primitive.material().name().is_some_and(|name| {
            let lower = name.to_ascii_lowercase();
            lower.ends_with("_mm_wheel") || lower == "wheel"
        })
    })
}

fn append_mesh(output: &mut MeshBuffers, input: &MeshBuffers) {
    let base = output.positions.len() as u32;
    output.positions.extend_from_slice(&input.positions);
    output.normals.extend_from_slice(&input.normals);
    output.uvs.extend_from_slice(&input.uvs);
    output.colors.extend_from_slice(&input.colors);
    output
        .indices
        .extend(input.indices.iter().map(|index| base + index));
}

/// Generic LOD fixtures can reference one shared `WHEEL` mesh from all four
/// `WHEEL_*` nodes. Nodes with the same orientation yield identical centred
/// geometry up to floating-point rounding; share that mesh in the baked pack
/// instead of duplicating it per corner, while keeping left/right orientation
/// variants (e.g. a 180-degree Y rotation) as distinct shared meshes.
fn meshes_share_wheel_geometry(a: &MeshBuffers, b: &MeshBuffers) -> bool {
    if a.positions.len() != b.positions.len()
        || a.normals.len() != b.normals.len()
        || a.uvs.len() != b.uvs.len()
        || a.colors.len() != b.colors.len()
        || a.indices != b.indices
    {
        return false;
    }
    let close3 = |left: [f32; 3], right: [f32; 3]| {
        left.iter()
            .zip(right.iter())
            .all(|(x, y)| (x - y).abs() <= 1e-4)
    };
    let close2 = |left: [f32; 2], right: [f32; 2]| {
        left.iter()
            .zip(right.iter())
            .all(|(x, y)| (x - y).abs() <= 1e-4)
    };
    a.positions
        .iter()
        .zip(&b.positions)
        .all(|(left, right)| close3(*left, *right))
        && a.normals
            .iter()
            .zip(&b.normals)
            .all(|(left, right)| close3(*left, *right))
        && a.uvs
            .iter()
            .zip(&b.uvs)
            .all(|(left, right)| close2(*left, *right))
        && a.colors
            .iter()
            .zip(&b.colors)
            .all(|(left, right)| close3(*left, *right))
}

/// Nodes split into `body_glass`. Side-mirror glass is opaque body geometry and
/// stays out of the semi-transparent windscreen mesh; Skort's `glass_mirror`
/// (a symmetric window copy) is still glass.
fn is_glass_split_node(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("GLASS") && !upper.contains("MIRROR_GLASS")
}

/// Exterior paint materials (e.g. `Vehicle_Exterior_mm_ext`) are body
/// geometry even when a node name contains `GLASS`; the Clio's
/// `LOD_A_GLASS_FRONT_mm_ext` is a painted roof/windscreen trim strip, not
/// window glass.
fn is_exterior_paint_material_name(name: Option<&str>) -> bool {
    name.is_some_and(|name| {
        let lower = name.to_ascii_lowercase();
        lower == "ext" || lower.ends_with("_ext")
    })
}

fn is_windows_material_name(name: Option<&str>) -> bool {
    name.is_some_and(|name| {
        let lower = name.to_ascii_lowercase();
        lower == "mm_windows" || lower.ends_with("_mm_windows")
    })
}

fn has_base_color_texture(material: &gltf::Material<'_>) -> bool {
    material
        .pbr_metallic_roughness()
        .base_color_texture()
        .is_some()
}

/// A lens primitive using a blank windows material (no base-colour texture) is
/// not a coloured textured light surface. Blank headlight lens covers are clear
/// glass covers, while blank taillight lens covers are opaque red lamp lenses
/// routed to `body_lens`. Textured windows lens materials (e.g. the Clio's
/// `car_windows` taillight colours) and `_mm_lights` lens materials go to
/// `body_lens`; headlight lens nodes on any windows material (blank or
/// textured) are clear/light glass covers.
fn is_glass_lens_material(material_name: Option<&str>, has_texture: bool) -> bool {
    is_windows_material_name(material_name) && !has_texture
}

/// Headlight lens nodes using a windows material (blank or textured, e.g. the
/// Clio's `*_mm_windows` nodes sampling the black headlight UV region of
/// `car_windows`) are clear/light headlight covers, not dark tinted windows or
/// coloured taillight lenses. `_mm_lights` headlight lenses stay in `body_lens`.
fn is_headlight_lens_node(name: &str) -> bool {
    is_lens_node(name) && name.to_ascii_uppercase().contains("HEADLIGHT")
}

/// Decide per primitive whether it belongs to the semi-transparent
/// `body_glass` mesh. Mirror glass stays opaque body geometry, a `GLASS_*`
/// node using exterior paint material stays in the body, and headlight lens
/// covers on a windows material (blank or textured) join `body_glass` with the
/// light headlight tint. Blank taillight lens covers are opaque red lamp
/// surfaces routed to `body_lens` and stay out of `body_glass`; textured
/// taillight lens windows stay in `body_lens` for brake/reverse splitting.
fn is_glass_split_primitive(
    node_name: &str,
    material_name: Option<&str>,
    has_texture: bool,
) -> bool {
    let upper = node_name.to_ascii_uppercase();
    if upper.contains("MIRROR_GLASS") {
        return false;
    }
    let glass_node = upper.contains("GLASS");
    if glass_node && !is_exterior_paint_material_name(material_name) {
        return true;
    }
    if is_lens_node(node_name) {
        let headlight_windows =
            is_headlight_lens_node(node_name) && is_windows_material_name(material_name);
        if headlight_windows || is_glass_lens_material(material_name, has_texture) {
            return !is_red_brake_lens_node(node_name);
        }
    }
    material_name == Some("Glass")
}

/// Non-glass, non-wheel cabin/interior nodes (including `_CAB` door trims) are
/// split into a separate `body_cabin` mesh so the renderer can hide interiors
/// outside cockpit views. Steering-wheel nodes stay skipped.
fn is_cabin_node(name: &str) -> bool {
    if is_steering_wheel_node(name) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if is_glass_split_node(name) || upper.contains("MIRROR_GLASS") {
        return false;
    }
    upper.contains("INTERIOR") || upper.contains("_CAB")
}

/// A high-mounted boot brake lamp (`BRAKES_BOOT`) routes to `body_lens` as an
/// untextured opaque red brake surface.
fn is_brake_boot_node(name: &str) -> bool {
    if is_steering_wheel_node(name) || is_cabin_node(name) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if upper.contains("WHEEL") || upper.contains("GLASS") || upper.contains("MIRROR") {
        return false;
    }
    upper.contains("BRAKES_BOOT") || upper.contains("BRAKE_BOOT")
}

/// Per-side brake lamp elements (`BRAKES_LEFT`/`BRAKES_RIGHT`) route into
/// `body_lens` alongside `BRAKES_BOOT` so braking lights the rear side clusters.
fn is_brake_side_node(name: &str) -> bool {
    if is_steering_wheel_node(name) || is_cabin_node(name) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if upper.contains("WHEEL") || upper.contains("GLASS") || upper.contains("MIRROR") {
        return false;
    }
    upper.contains("BRAKES_LEFT") || upper.contains("BRAKES_RIGHT")
}

/// Brake lamp nodes (`BRAKES_BOOT`, `BRAKES_LEFT`, `BRAKES_RIGHT`) routed to
/// `body_lens` as untextured opaque red vertices.
fn is_brake_lens_node(name: &str) -> bool {
    is_brake_boot_node(name) || is_brake_side_node(name)
}

/// `BODY_mm_lights` nodes carry the main lamp-cluster geometry (for example the
/// Clio's dark-grey reverse strip and surrounding inner light surfaces). They
/// route into `body_lens` with their source lights atlas texture and vertex
/// colours so the renderer can split brake/reverse triangles out of the
/// cluster. Other non-lens `_mm_lights` nodes (bumpers, boot, mirrors, hood,
/// chassis) stay static in `body_lights`.
fn is_body_lights_node(name: &str) -> bool {
    if is_steering_wheel_node(name) || is_cabin_node(name) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if upper.contains("WHEEL") || upper.contains("GLASS") || upper.contains("MIRROR") {
        return false;
    }
    upper.contains("BODY_MM_LIGHTS")
}

/// Headlight/taillight lens nodes. Their destination depends on the primitive
/// material: headlight lens covers on a windows material (blank or textured)
/// go to `body_glass`, while blank `_mm_windows` taillight lens covers,
/// textured windows taillight lens colours, and `_mm_lights` lenses go to
/// `body_lens`. `BODY_mm_lights` main lamp-cluster geometry also routes to
/// `body_lens`. Boot-lid lens strips (`TAILLIGHT_LENS_BOOT*`) are lens
/// clusters too and route to textured `body_lens` with their windows texture
/// and colours. Mirror nodes are not light lenses.
fn is_lens_node(name: &str) -> bool {
    if is_steering_wheel_node(name) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if upper.contains("WHEEL")
        || upper.contains("GLASS")
        || upper.contains("MIRROR")
        || is_cabin_node(name)
    {
        return false;
    }
    is_brake_lens_node(name) || is_body_lights_node(name) || upper.contains("LENS")
}

/// A blank `_mm_windows` taillight lens node routed to `body_lens` as an
/// opaque red lamp lens.
fn is_taillight_lens_node(name: &str) -> bool {
    is_lens_node(name) && name.to_ascii_uppercase().contains("TAILLIGHT")
}

/// Lens nodes that are opaque red brake lamps (`TAILLIGHT_LENS*`, the
/// high-mounted `BRAKES_BOOT` lamp, and `BRAKES_LEFT`/`BRAKES_RIGHT`).
fn is_red_brake_lens_node(name: &str) -> bool {
    is_brake_lens_node(name) || is_taillight_lens_node(name)
}

/// Tint for a clear lens cover that joins `body_glass`. Only the headlight
/// role overrides the regular dark window glass colour.
fn lens_glass_vertex_color(name: &str) -> Option<[f32; 3]> {
    if !is_lens_node(name) {
        return None;
    }
    if name.to_ascii_uppercase().contains("HEADLIGHT") {
        Some(HEADLIGHT_LENS_GLASS_COLOR)
    } else {
        None
    }
}

/// Opaque red vertex colour for blank taillight lens covers and brake lamps
/// routed into `body_lens`, so braking lights the lens through
/// `split_rear_lights`.
fn lens_light_vertex_color(
    name: &str,
    material_name: Option<&str>,
    has_texture: bool,
) -> Option<[f32; 3]> {
    if is_brake_lens_node(name) {
        return Some(TAILLIGHT_LENS_LIGHT_COLOR);
    }
    (is_taillight_lens_node(name) && is_glass_lens_material(material_name, has_texture))
        .then_some(TAILLIGHT_LENS_LIGHT_COLOR)
}

/// Non-lens nodes split into `body_lights`: source `_mm_lights` nodes such as
/// bumper reflectors, boot latches, and internal light surfaces. Full `GLASS`
/// nodes, `MIRROR_GLASS`, and lens nodes stay out of this split.
fn is_lights_node(name: &str) -> bool {
    if is_steering_wheel_node(name) || is_lens_node(name) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if upper.contains("WHEEL") || upper.contains("GLASS") || is_cabin_node(name) {
        return false;
    }
    upper.contains("MM_LIGHTS") || upper.ends_with("_LIGHTS")
}

fn is_steering_wheel_node(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("STEERING") && upper.contains("WHEEL")
}

pub fn import_car(path: &Path) -> Result<ImportedCar> {
    import_car_with_textures(path, false)
}

pub fn import_car_scaled(path: &Path, scale: f32) -> Result<ImportedCar> {
    import_car_with_textures_scaled(path, false, scale)
}

pub fn import_car_with_textures(path: &Path, use_textures: bool) -> Result<ImportedCar> {
    import_car_with_textures_scaled(path, use_textures, 1.0)
}

pub fn import_car_with_textures_scaled(
    path: &Path,
    use_textures: bool,
    scale: f32,
) -> Result<ImportedCar> {
    if !scale.is_finite() || scale <= 0.0 {
        bail!("car scale must be a positive finite number, got {scale}");
    }
    let (document, buffers, images) =
        gltf::import(path).with_context(|| format!("failed to import {}", path.display()))?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .context("GLB has no scene")?;

    let yaw = Mat4::from_rotation_y(std::f32::consts::PI);
    let scale_transform = if scale == 1.0 {
        Mat4::IDENTITY
    } else {
        Mat4::from_scale(Vec3::splat(scale))
    };
    let mut body_groups: Vec<BodyGroup> = Vec::new();
    let mut glass = empty_mesh();
    let mut dashboard = empty_mesh();
    let mut cabin = empty_mesh();
    let mut light_groups: Vec<LightsGroup> = Vec::new();
    let mut lens_groups: Vec<LensGroup> = Vec::new();
    let mut wheels = Vec::new();
    let mut wheel_parts = Vec::new();
    let mut warnings = Vec::new();
    let mut removed_logos = 0;
    let mut stack = scene
        .nodes()
        .map(|node| (node, Mat4::IDENTITY))
        .collect::<Vec<_>>();

    while let Some((node, parent)) = stack.pop() {
        let local = Mat4::from_cols_array_2d(&node.transform().matrix());
        let world = parent * local;
        let car = if scale == 1.0 {
            yaw * world
        } else {
            scale_transform * yaw * world
        };
        let name = node.name().unwrap_or("").to_string();
        let upper = name.to_ascii_uppercase();
        if is_steering_wheel_node(&name) {
            // The shared sports steering wheel is embedded by the bake; skip
            // any source steering-wheel assembly so it is not mistaken for a
            // fifth road wheel or merged into the body.
            continue;
        }

        if let Some(mesh) = node.mesh() {
            if upper.contains("WHEEL") || mesh_has_wheel_material(&mesh) {
                let center = wheel_center(car, &mesh, &buffers)?;
                let mut wheel_data = WheelMeshData::new();
                for primitive in mesh.primitives() {
                    wheel_data
                        .append_wheel_primitive(&primitive, &buffers, &images, car, center)?;
                }
                wheels.push(WheelImport {
                    source_name: name,
                    data: wheel_data,
                    center,
                });
            } else if is_wheel_assembly_part(&name) {
                // Models such as the Shelby GT500 export the rim, tyre, and
                // brake rotor as separate corner nodes sharing one transform.
                // Merge tyre/rotor geometry into the matching wheel below so
                // the wheel radius and rotation include them; calipers remain
                // static body geometry.
                let center = wheel_center(car, &mesh, &buffers)?;
                let mut part_data = WheelMeshData::new();
                for primitive in mesh.primitives() {
                    part_data.append_wheel_primitive(&primitive, &buffers, &images, car, center)?;
                }
                wheel_parts.push(WheelPart {
                    source_name: name,
                    data: part_data,
                    center,
                });
            } else if upper.contains("LOGO") {
                removed_logos += 1;
            } else if upper.contains("DASHBOARD") {
                for primitive in mesh.primitives() {
                    append_primitive(
                        &mut dashboard,
                        &primitive,
                        &buffers,
                        &images,
                        car,
                        None,
                        None,
                    )?;
                }
            } else if is_cabin_node(&name) {
                for primitive in mesh.primitives() {
                    append_primitive(&mut cabin, &primitive, &buffers, &images, car, None, None)?;
                }
            } else {
                for primitive in mesh.primitives() {
                    let material = primitive.material();
                    let material_name = material.name();
                    let texture = has_base_color_texture(&material);
                    if is_glass_split_primitive(&name, material_name, texture) {
                        let glass_color = lens_glass_vertex_color(&name)
                            .or_else(|| standard_glass_vertex_color(&material));
                        append_primitive(
                            &mut glass,
                            &primitive,
                            &buffers,
                            &images,
                            car,
                            None,
                            glass_color,
                        )?;
                    } else if is_lens_node(&name) {
                        // Brake lamps (`BRAKES_BOOT` and `BRAKES_LEFT`/
                        // `BRAKES_RIGHT`) are untextured opaque red lenses,
                        // even though their source nodes use the `_mm_lights`
                        // atlas material.
                        let texture_image = if is_brake_lens_node(&name) {
                            None
                        } else {
                            primitive_texture_image(&primitive)
                        };
                        let group_index = lens_groups
                            .iter()
                            .position(|group| group.image == texture_image);
                        let group_index = match group_index {
                            Some(index) => index,
                            None => {
                                lens_groups.push(LensGroup {
                                    image: texture_image,
                                    mesh: empty_mesh(),
                                });
                                lens_groups.len() - 1
                            }
                        };
                        // Keep the source-sampled vertex colours for lens
                        // splitting even when the mesh gets a real texture.
                        // Blank taillight lens covers override the material colour
                        // with the opaque red brake-light lens colour.
                        let vertex_color = lens_light_vertex_color(&name, material_name, texture);
                        append_primitive(
                            &mut lens_groups[group_index].mesh,
                            &primitive,
                            &buffers,
                            &images,
                            car,
                            None,
                            vertex_color,
                        )?;
                    } else if is_lights_node(&name) {
                        let texture_image = primitive_texture_image(&primitive);
                        let group_index = light_groups
                            .iter()
                            .position(|group| group.image == texture_image);
                        let group_index = match group_index {
                            Some(index) => index,
                            None => {
                                light_groups.push(LightsGroup {
                                    image: texture_image,
                                    mesh: empty_mesh(),
                                });
                                light_groups.len() - 1
                            }
                        };
                        // Keep the source-sampled vertex colours for renderer
                        // light classification even when the mesh gets a real
                        // light texture.
                        append_primitive(
                            &mut light_groups[group_index].mesh,
                            &primitive,
                            &buffers,
                            &images,
                            car,
                            None,
                            None,
                        )?;
                    } else {
                        let texture_image = primitive_texture_image(&primitive);
                        // Group by source image, not only by dimensions: two
                        // same-size source textures must keep their own
                        // material/UV mapping instead of merging into the
                        // first image.
                        let key = texture_image;
                        let group_index = body_groups.iter().position(|group| group.key == key);
                        let group_index = match group_index {
                            Some(index) => index,
                            None => {
                                body_groups.push(BodyGroup {
                                    key,
                                    image: texture_image,
                                    mesh: empty_mesh(),
                                });
                                body_groups.len() - 1
                            }
                        };
                        let sample_light_color = upper.contains("LGT") || upper.contains("RLGTP");
                        append_primitive(
                            &mut body_groups[group_index].mesh,
                            &primitive,
                            &buffers,
                            &images,
                            car,
                            None,
                            if use_textures && texture_image.is_some() && !sample_light_color {
                                Some([1.0, 1.0, 1.0])
                            } else {
                                None
                            },
                        )?;
                    }
                }
            }
        }

        for child in node.children() {
            stack.push((child, world));
        }
    }

    if body_groups.is_empty() {
        bail!("GLB has no body mesh");
    }
    if wheels.len() != 4 {
        bail!(
            "GLB must contain four wheel nodes; found {} ({:?})",
            wheels.len(),
            wheels
                .iter()
                .map(|wheel| wheel.source_name.as_str())
                .collect::<Vec<_>>()
        );
    }

    let match_tolerance = 0.25 * scale.max(1.0);
    for part in wheel_parts {
        let nearest = wheels
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.center
                    .distance_squared(part.center)
                    .total_cmp(&b.center.distance_squared(part.center))
            })
            .map(|(index, wheel)| (index, wheel.center.distance(part.center)));
        if let Some((index, _)) = nearest.filter(|(_, distance)| *distance <= match_tolerance) {
            wheels[index].data.append_mesh(&part.data);
        } else {
            warnings.push(format!(
                "unmatched wheel assembly part {} kept as body geometry",
                part.source_name
            ));
            let mut translated = part.data.mesh;
            for position in &mut translated.positions {
                for (axis, offset) in position.iter_mut().zip(part.center.to_array()) {
                    *axis += offset;
                }
            }
            body_groups.push(BodyGroup {
                key: None,
                image: None,
                mesh: translated,
            });
        }
    }

    wheels.sort_by(|a, b| {
        let a_front = a.center.z < 0.0;
        let a_left = a.center.x < 0.0;
        let b_front = b.center.z < 0.0;
        let b_left = b.center.x < 0.0;
        (!a_front, !a_left).cmp(&(!b_front, !b_left))
    });

    body_groups.sort_by(|a, b| {
        b.mesh
            .positions
            .len()
            .cmp(&a.mesh.positions.len())
            .then_with(|| a.key.cmp(&b.key))
    });
    // Without a baked texture atlas the per-material body split has no visual
    // purpose and makes the renderer mistake `body_interior` for a cockpit.
    // Merge every body group into a single `body` mesh so the stock body
    // grouping is preserved. With textures we keep the per-group meshes and
    // their generated atlases.
    if !use_textures && body_groups.len() > 1 {
        let mut merged = empty_mesh();
        for group in body_groups.drain(..) {
            let base = merged.positions.len() as u32;
            merged.positions.extend(group.mesh.positions);
            merged.normals.extend(group.mesh.normals);
            merged.uvs.extend(group.mesh.uvs);
            merged.colors.extend(group.mesh.colors);
            merged
                .indices
                .extend(group.mesh.indices.into_iter().map(|index| base + index));
        }
        body_groups.push(BodyGroup {
            key: None,
            image: None,
            mesh: merged,
        });
    }
    let body_bounds = body_groups
        .iter()
        .map(|group| bounds(&group.mesh))
        .reduce(|current, next| merge_bounds(Some(current), &next))
        .unwrap_or(Aabb {
            min: [0.0; 3],
            max: [0.0; 3],
        });
    let body_bounds = if dashboard.positions.is_empty() {
        body_bounds
    } else {
        merge_bounds(Some(body_bounds), &bounds(&dashboard))
    };
    let body_bounds = if cabin.positions.is_empty() {
        body_bounds
    } else {
        merge_bounds(Some(body_bounds), &bounds(&cabin))
    };
    light_groups.retain(|group| !group.mesh.positions.is_empty() && !group.mesh.indices.is_empty());
    light_groups.sort_by_key(|group| group.image.unwrap_or(usize::MAX));
    lens_groups.retain(|group| !group.mesh.positions.is_empty() && !group.mesh.indices.is_empty());
    lens_groups.sort_by_key(|group| group.image.unwrap_or(usize::MAX));
    let body_bounds = light_groups
        .iter()
        .map(|group| &group.mesh)
        .chain(lens_groups.iter().map(|group| &group.mesh))
        .fold(body_bounds, |current, mesh| {
            merge_bounds(Some(current), &bounds(mesh))
        });
    let mut textures = Vec::new();
    let mut materials = Vec::new();
    let mut meshes = Vec::new();
    let mut mesh_buffers = Vec::new();
    let mut body_texture_found = false;
    for (index, group) in body_groups.into_iter().enumerate() {
        let texture = if use_textures {
            group
                .image
                .map(|image_index| {
                    let image = &images[image_index];
                    let max_dim = if image.width.max(image.height) >= 2048 {
                        1024
                    } else {
                        512
                    };
                    import_texture(image, max_dim, &format!("body_{index}"), &mut textures)
                })
                .transpose()?
        } else {
            None
        };
        body_texture_found |= texture.is_some();
        let material = materials.len() as u16;
        materials.push(MaterialRef {
            name: if index == 0 {
                String::from("imported_body")
            } else {
                format!("imported_body_{index}")
            },
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.6,
            base_color_texture: texture,
            outline: index == 0,
        });
        let name = match index {
            0 => String::from("body"),
            1 => String::from("body_interior"),
            _ => format!("body_{index}"),
        };
        meshes.push(mesh_ref(&name, &group.mesh, material));
        mesh_buffers.push(group.mesh);
    }
    let wheel_texture = prepare_wheel_texture(&mut wheels, &images, &mut textures)?;
    let wheel_material = materials.len() as u16;
    let glass_material = wheel_material + 1;
    let dashboard_material = glass_material + 1;
    let mut wheel_visuals = Vec::with_capacity(4);
    let mut world_bounds = Some(body_bounds);
    let first_wheel_mesh = meshes.len();

    for wheel in wheels {
        let wheel_bounds = bounds(&wheel.data.mesh);
        let extent = [
            wheel_bounds.max[0] - wheel_bounds.min[0],
            wheel_bounds.max[1] - wheel_bounds.min[1],
            wheel_bounds.max[2] - wheel_bounds.min[2],
        ];
        let width = extent[0];
        let radius = extent[1].max(extent[2]) * 0.5;
        let is_front = wheel.center.z < 0.0;
        let is_left = wheel.center.x < 0.0;
        let label = match (is_front, is_left) {
            (true, true) => "FL",
            (true, false) => "FR",
            (false, true) => "RL",
            (false, false) => "RR",
        };
        let mesh_index = (first_wheel_mesh..meshes.len())
            .find(|&index| {
                meshes[index].material == wheel_material
                    && meshes_share_wheel_geometry(&mesh_buffers[index], &wheel.data.mesh)
            })
            .unwrap_or_else(|| {
                let index = meshes.len();
                meshes.push(mesh_ref(
                    &format!("wheel_{label}"),
                    &wheel.data.mesh,
                    wheel_material,
                ));
                mesh_buffers.push(wheel.data.mesh.clone());
                index
            });
        wheel_visuals.push(WheelVisual {
            name: label.to_string(),
            mesh: mesh_index as u32,
            transform: NodeTransform {
                translation: wheel.center.to_array(),
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
            radius,
            width,
            is_front,
            is_left,
        });

        let translated = Aabb {
            min: [
                wheel_bounds.min[0] + wheel.center.x,
                wheel_bounds.min[1] + wheel.center.y,
                wheel_bounds.min[2] + wheel.center.z,
            ],
            max: [
                wheel_bounds.max[0] + wheel.center.x,
                wheel_bounds.max[1] + wheel.center.y,
                wheel_bounds.max[2] + wheel.center.z,
            ],
        };
        world_bounds = Some(merge_bounds(world_bounds, &translated));
    }

    if !glass.positions.is_empty() && !glass.indices.is_empty() {
        meshes.push(mesh_ref("body_glass", &glass, glass_material));
        mesh_buffers.push(glass);
    }

    let has_dashboard = !dashboard.positions.is_empty() && !dashboard.indices.is_empty();
    if has_dashboard {
        meshes.push(mesh_ref("body_dashboard", &dashboard, dashboard_material));
        mesh_buffers.push(dashboard);
    }
    let has_cabin = !cabin.positions.is_empty() && !cabin.indices.is_empty();

    let wheels: [WheelVisual; 4] = wheel_visuals
        .try_into()
        .map_err(|_| anyhow::anyhow!("GLB did not produce four wheel visuals"))?;
    materials.push(MaterialRef {
        name: String::from("imported_wheel"),
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.8,
        base_color_texture: wheel_texture,
        outline: true,
    });
    materials.push(MaterialRef {
        name: String::from("imported_glass"),
        base_color: [0.035, 0.045, 0.055, 0.32],
        metallic: 0.0,
        roughness: 0.1,
        base_color_texture: None,
        outline: false,
    });
    if has_dashboard {
        materials.push(MaterialRef {
            name: String::from("imported_dashboard"),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.8,
            base_color_texture: None,
            outline: false,
        });
    }
    if has_cabin {
        let cabin_material = materials.len() as u16;
        materials.push(MaterialRef {
            name: String::from("imported_cabin"),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.8,
            base_color_texture: None,
            outline: false,
        });
        meshes.push(mesh_ref("body_cabin", &cabin, cabin_material));
        mesh_buffers.push(cabin);
    }
    let mut light_texture_cache: HashMap<usize, u32> = HashMap::new();
    for (index, group) in light_groups.into_iter().enumerate() {
        let texture = match group.image {
            Some(image_index) => {
                let texture_index = if let Some(&existing) = light_texture_cache.get(&image_index) {
                    existing
                } else {
                    let imported = import_texture(
                        &images[image_index],
                        512,
                        &format!("lights_{index}"),
                        &mut textures,
                    )?;
                    light_texture_cache.insert(image_index, imported);
                    imported
                };
                Some(texture_index)
            }
            None => None,
        };
        let lights_material = materials.len() as u16;
        materials.push(MaterialRef {
            name: if index == 0 {
                String::from("imported_lights")
            } else {
                format!("imported_lights_{}", index + 1)
            },
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.6,
            base_color_texture: texture,
            outline: false,
        });
        let mesh_name = if index == 0 {
            String::from("body_lights")
        } else {
            format!("body_lights_{}", index + 1)
        };
        meshes.push(mesh_ref(&mesh_name, &group.mesh, lights_material));
        mesh_buffers.push(group.mesh);
    }
    for (index, group) in lens_groups.into_iter().enumerate() {
        let texture = match group.image {
            Some(image_index) => {
                let texture_index = if let Some(&existing) = light_texture_cache.get(&image_index) {
                    existing
                } else {
                    let imported = import_texture(
                        &images[image_index],
                        512,
                        &format!("lens_{index}"),
                        &mut textures,
                    )?;
                    light_texture_cache.insert(image_index, imported);
                    imported
                };
                Some(texture_index)
            }
            None => None,
        };
        let lens_material = materials.len() as u16;
        materials.push(MaterialRef {
            name: if index == 0 {
                String::from("imported_lens")
            } else {
                format!("imported_lens_{}", index + 1)
            },
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.6,
            base_color_texture: texture,
            outline: false,
        });
        let mesh_name = if index == 0 {
            String::from("body_lens")
        } else {
            format!("body_lens_{}", index + 1)
        };
        meshes.push(mesh_ref(&mesh_name, &group.mesh, lens_material));
        mesh_buffers.push(group.mesh);
    }

    let visual = CarVisual {
        meshes,
        materials,
        textures,
        mesh_buffers,
        body: NodeTransform {
            translation: [0.0, 0.0, 0.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        },
        wheels,
        steering_wheel: None,
    };
    let physics = physics_from_visual(&visual.wheels)?;

    if removed_logos > 0 {
        warnings.push(format!("removed {removed_logos} logo node(s)"));
    }
    if use_textures && body_texture_found {
        warnings.push("imported body base-colour texture".to_string());
    }
    if wheel_texture.is_some() {
        warnings.push("imported wheel base-colour texture".to_string());
    }
    if !use_textures {
        warnings.push("baked source materials and palette texture into vertex colours".to_string());
    }
    warnings.push("glass split into a semi-transparent mesh".to_string());

    Ok(ImportedCar {
        physics,
        visual,
        bounds: world_bounds.unwrap_or(body_bounds),
        warnings,
    })
}

const SHARED_STEERING_WHEEL_GLB: &[u8] =
    include_bytes!("../../../fixtures/steering-wheels/sport_steering_wheel.glb");

/// Convert authored steering wheel calibration into a car-local node transform.
///
/// `rotation_deg` is XYZ Euler in degrees applied X then Y then Z (`Rz * Ry *
/// Rx`), and `scale` is uniform.
pub fn steering_wheel_transform(calibration: &SteeringWheelCalibration) -> NodeTransform {
    let [rx, ry, rz] = calibration.rotation_deg.map(f32::to_radians);
    let rotation =
        Quat::from_rotation_z(rz) * Quat::from_rotation_y(ry) * Quat::from_rotation_x(rx);
    let [x, y, z] = calibration.position;
    let scale = calibration.scale;
    NodeTransform {
        translation: [x, y, z],
        rotation_xyzw: rotation.to_array(),
        scale: [scale, scale, scale],
    }
}

const INTERIOR_COCKPIT_EYE: [f32; 3] = [-0.4, 1.10, 0.1];
const OPEN_WHEEL_COCKPIT_EYE: [f32; 3] = [0.0, 0.84, 0.16];
const DEFAULT_COCKPIT_EYE: [f32; 3] = [-0.35, 1.10, 0.25];

/// Cockpit eye shared with the renderer heuristics: explicit calibration
/// wins, then the open-wheel mass override, then source interior, then the
/// tuning default.
fn fallback_cockpit_eye(
    has_interior: bool,
    mass: f32,
    calibration: Option<&CarCalibration>,
) -> [f32; 3] {
    if let Some(eye) = calibration
        .and_then(|calibration| calibration.cockpit_camera)
        .map(|shot| shot.eye)
    {
        return eye;
    }
    if mass < 900.0 {
        OPEN_WHEEL_COCKPIT_EYE
    } else if has_interior {
        INTERIOR_COCKPIT_EYE
    } else {
        DEFAULT_COCKPIT_EYE
    }
}

/// Fallback steering wheel placement derived from the cockpit eye.
///
/// The wheel sits 0.42 m ahead of the eye along -Z (0.34 m for open-wheel
/// cars so it stays between the dash and driver seat), 0.22 m below the eye
/// line, tilted back 18 degrees about X so the top of the rim leans toward the
/// windscreen. Open-wheel cars sit an extra 75 mm lower with a 0.9 scale;
/// otherwise scale stays real-world 1.0 because the shared wheel GLB is
/// modelled at real scale regardless of car import scale.
fn default_steering_wheel_transform(
    bounds: Aabb,
    has_interior: bool,
    mass: f32,
    calibration: Option<&CarCalibration>,
) -> NodeTransform {
    let eye = fallback_cockpit_eye(has_interior, mass, calibration);
    let open_wheel = mass < 900.0;
    let ahead = if open_wheel { 0.34 } else { 0.42 };
    let drop = if open_wheel { 0.075 } else { 0.0 };
    let mut position = [eye[0], eye[1] - 0.22 - drop, eye[2] - ahead];
    let clamp = |value: f32, min: f32, max: f32| {
        if max - min > 1e-3 {
            value.clamp(min, max)
        } else {
            (min + max) * 0.5
        }
    };
    position = [
        clamp(position[0], bounds.min[0], bounds.max[0]),
        clamp(position[1], bounds.min[1], bounds.max[1]),
        clamp(position[2], bounds.min[2], bounds.max[2]),
    ];
    let tilt = Quat::from_rotation_x((-18.0f32).to_radians());
    let scale = if open_wheel { 0.9 } else { 1.0 };
    NodeTransform {
        translation: position,
        rotation_xyzw: tilt.to_array(),
        scale: [scale, scale, scale],
    }
}

/// Embed the shared sports steering wheel mesh into a baked car visual.
///
/// The source GLB materials are merged into one vertex-coloured mesh using a
/// single `imported_steering_wheel` material; the source leather image is only
/// an `EXT_materials_bump` bump map and is not imported as a base-colour
/// texture. Explicit `calibration.steering_wheel` wins; otherwise a derived
/// fallback placement is stored on `CarVisual`.
pub fn attach_shared_steering_wheel(
    visual: &mut CarVisual,
    bounds: Aabb,
    mass: f32,
    calibration: Option<&CarCalibration>,
) -> Result<()> {
    let has_interior = visual
        .meshes
        .iter()
        .any(|mesh| mesh.name == "body_interior");
    let placement = match calibration.and_then(|calibration| calibration.steering_wheel) {
        Some(steering) => steering_wheel_transform(&steering),
        None => default_steering_wheel_transform(bounds, has_interior, mass, calibration),
    };
    visual.steering_wheel = Some(placement);
    if visual
        .meshes
        .iter()
        .any(|mesh| mesh.name == "steering_wheel")
    {
        return Ok(());
    }
    let (document, buffers, images) = gltf::import_slice(SHARED_STEERING_WHEEL_GLB)
        .context("failed to import shared steering wheel GLB")?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .context("shared steering wheel GLB has no scene")?;
    let mut wheel_mesh = empty_mesh();
    let mut stack = scene
        .nodes()
        .map(|node| (node, Mat4::IDENTITY))
        .collect::<Vec<_>>();
    while let Some((node, parent)) = stack.pop() {
        let local = Mat4::from_cols_array_2d(&node.transform().matrix());
        let world = parent * local;
        if let Some(mesh) = node.mesh() {
            for primitive in mesh.primitives() {
                append_primitive(
                    &mut wheel_mesh,
                    &primitive,
                    &buffers,
                    &images,
                    world,
                    None,
                    None,
                )?;
            }
        }
        for child in node.children() {
            stack.push((child, world));
        }
    }
    if wheel_mesh.positions.is_empty() || wheel_mesh.indices.is_empty() {
        bail!("shared steering wheel GLB has no geometry");
    }
    let material = visual.materials.len() as u16;
    visual.materials.push(MaterialRef {
        name: String::from("imported_steering_wheel"),
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.6,
        base_color_texture: None,
        outline: false,
    });
    visual
        .meshes
        .push(mesh_ref("steering_wheel", &wheel_mesh, material));
    visual.mesh_buffers.push(wheel_mesh);
    Ok(())
}

/// Resolve a wheel's pivot. Most exporters place the wheel node's origin at the
/// hub, but mesh-at-origin exporters (e.g. the Car Model Workbench) bake the
/// hub offset into the vertex positions and leave the node transform identity.
/// Keep the node origin when it lies inside the wheel geometry and fall back to
/// the geometry bounds centre otherwise.
fn wheel_center(
    matrix: Mat4,
    mesh: &gltf::Mesh<'_>,
    buffers: &[gltf::buffer::Data],
) -> Result<Vec3> {
    let node_center = matrix.transform_point3(Vec3::ZERO);
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut has_positions = false;
    for primitive in mesh.primitives() {
        let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()].0));
        let Some(positions) = reader.read_positions() else {
            continue;
        };
        for position in positions {
            let world = matrix.transform_point3(Vec3::from_array(position));
            min = min.min(world);
            max = max.max(world);
            has_positions = true;
        }
    }
    if !has_positions {
        return Ok(node_center);
    }
    let extent = (max - min).max_element();
    let epsilon = 1e-5 * extent.max(1.0);
    let inside = (0..3).all(|axis| {
        node_center[axis] >= min[axis] - epsilon && node_center[axis] <= max[axis] + epsilon
    });
    if inside {
        Ok(node_center)
    } else {
        Ok((min + max) * 0.5)
    }
}

fn primitive_texture_image(primitive: &gltf::Primitive<'_>) -> Option<usize> {
    primitive
        .material()
        .pbr_metallic_roughness()
        .base_color_texture()
        .map(|info| info.texture().source().index())
}

fn source_image_to_rgba(source: &gltf::image::Data, name: &str) -> Result<image::RgbaImage> {
    if source.width == 0 || source.height == 0 {
        bail!("texture {name} has zero dimensions");
    }
    let mut rgba = Vec::with_capacity(source.width as usize * source.height as usize * 4);
    for pixel in 0..source.width as usize * source.height as usize {
        match source.format {
            Format::R8G8B8A8 => {
                let offset = pixel * 4;
                rgba.extend_from_slice(&source.pixels[offset..offset + 4]);
            }
            Format::R8G8B8 => {
                let offset = pixel * 3;
                rgba.extend_from_slice(&source.pixels[offset..offset + 3]);
                rgba.push(255);
            }
            Format::R8G8 => {
                let offset = pixel * 2;
                rgba.push(source.pixels[offset]);
                rgba.push(source.pixels[offset + 1]);
                rgba.push(0);
                rgba.push(255);
            }
            Format::R8 => {
                let value = source.pixels[pixel];
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
            _ => bail!("unsupported texture format for {name}"),
        }
    }
    image::RgbaImage::from_raw(source.width, source.height, rgba)
        .with_context(|| format!("failed to create image for {name}"))
}

fn push_texture(image: image::RgbaImage, name: &str, textures: &mut Vec<TextureRef>) -> u32 {
    let (width, height) = image.dimensions();
    let pixels = image.into_raw();
    let hash: [u8; 32] = Sha256::digest(&pixels).into();
    let index = textures.len() as u32;
    textures.push(TextureRef {
        name: format!("{name}_{width}x{height}"),
        mime: String::from("image/png"),
        hash,
        width,
        height,
        rgba8: pixels,
    });
    index
}

fn import_texture(
    source: &gltf::image::Data,
    max_dim: u32,
    name: &str,
    textures: &mut Vec<TextureRef>,
) -> Result<u32> {
    let mut image = source_image_to_rgba(source, name)?;
    let longest = source.width.max(source.height);
    if longest > max_dim {
        let scale = max_dim as f32 / longest as f32;
        let width = ((source.width as f32 * scale).round() as u32).max(1);
        let height = ((source.height as f32 * scale).round() as u32).max(1);
        image = image::imageops::resize(&image, width, height, FilterType::Lanczos3);
    }
    Ok(push_texture(image, name, textures))
}

/// Build one wheel texture atlas when textured wheel primitives reference
/// several distinct source images, and remap wheel UVs into the atlas honouring
/// each source image's sampler wrap modes. Returns `None` when there are no
/// textured wheel primitives.
fn prepare_wheel_texture(
    wheels: &mut [WheelImport],
    images: &[gltf::image::Data],
    textures: &mut Vec<TextureRef>,
) -> Result<Option<u32>> {
    let mut specs: Vec<WheelTileSpec> = Vec::new();
    for wheel in wheels.iter() {
        let data = &wheel.data;
        for (index, source) in data.uv_sources.iter().enumerate() {
            let Some(key) = *source else {
                continue;
            };
            let uv = data.mesh.uvs.get(index).copied().unwrap_or([0.0, 0.0]);
            if let Some(spec) = specs.iter_mut().find(|spec| spec.key == key) {
                spec.include(uv);
            } else {
                specs.push(WheelTileSpec {
                    key,
                    min: uv,
                    max: uv,
                });
            }
        }
    }
    if specs.is_empty() {
        return Ok(None);
    }

    let mut plans = Vec::with_capacity(specs.len());
    for spec in &specs {
        let source = images.get(spec.key.image).with_context(|| {
            format!("wheel material references missing image {}", spec.key.image)
        })?;
        if source.width == 0 || source.height == 0 {
            bail!("wheel texture image {} has zero dimensions", spec.key.image);
        }
        let x_plan = wheel_axis_plan(spec.min[0], spec.max[0], spec.key.wrap_s);
        let y_plan = wheel_axis_plan(spec.min[1], spec.max[1], spec.key.wrap_t);
        let scale = (WHEEL_TILE_MAX_DIM as f32 / source.width.max(source.height) as f32)
            .min(WHEEL_CELL_MAX_INNER_DIM as f32 / (source.width as f32 * x_plan.copies as f32))
            .min(WHEEL_CELL_MAX_INNER_DIM as f32 / (source.height as f32 * y_plan.copies as f32))
            .min(1.0);
        let base_width = ((source.width as f32 * scale).round() as u32)
            .max(1)
            .min((WHEEL_CELL_MAX_INNER_DIM / x_plan.copies.max(1)).max(1));
        let base_height = ((source.height as f32 * scale).round() as u32)
            .max(1)
            .min((WHEEL_CELL_MAX_INNER_DIM / y_plan.copies.max(1)).max(1));
        let cell_width = base_width * x_plan.copies + 2 * WHEEL_ATLAS_PAD;
        let cell_height = base_height * y_plan.copies + 2 * WHEEL_ATLAS_PAD;
        plans.push(WheelTilePlan {
            key: spec.key,
            start_x: x_plan.start,
            copies_x: x_plan.copies,
            start_y: y_plan.start,
            copies_y: y_plan.copies,
            base_width,
            base_height,
            cell_x: 0,
            cell_y: 0,
            cell_width,
            cell_height,
        });
    }

    let mut items: Vec<(u32, u32)> = plans
        .iter()
        .map(|plan| (plan.cell_width, plan.cell_height))
        .collect();
    let white_item = items.len();
    items.push((WHEEL_WHITE_PATCH, WHEEL_WHITE_PATCH));
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| {
        items[b]
            .1
            .cmp(&items[a].1)
            .then_with(|| items[b].0.cmp(&items[a].0))
            .then_with(|| a.cmp(&b))
    });
    let total_area: u64 = items
        .iter()
        .map(|(width, height)| u64::from(*width) * u64::from(*height))
        .sum();
    let max_width = items.iter().map(|(width, _)| *width).max().unwrap_or(1);
    let target_width = (((total_area as f64).sqrt() * 1.15).ceil() as u32)
        .max(max_width)
        .max(1);
    let mut placements = vec![(0u32, 0u32); items.len()];
    let mut cursor_x = 0u32;
    let mut cursor_y = 0u32;
    let mut row_height = 0u32;
    let mut atlas_width = 0u32;
    for item_index in order {
        let (width, height) = items[item_index];
        if cursor_x > 0 && cursor_x + width > target_width {
            cursor_x = 0;
            cursor_y += row_height;
            row_height = 0;
        }
        placements[item_index] = (cursor_x, cursor_y);
        cursor_x += width;
        row_height = row_height.max(height);
        atlas_width = atlas_width.max(cursor_x);
    }
    let atlas_height = cursor_y + row_height;
    if atlas_width == 0 || atlas_height == 0 {
        bail!("wheel texture atlas has zero dimensions");
    }
    let (white_x, white_y) = placements[white_item];
    let white_uv = [
        (white_x as f32 + WHEEL_WHITE_PATCH as f32 * 0.5) / atlas_width as f32,
        (white_y as f32 + WHEEL_WHITE_PATCH as f32 * 0.5) / atlas_height as f32,
    ];
    let mut atlas =
        image::RgbaImage::from_pixel(atlas_width, atlas_height, image::Rgba([255, 255, 255, 255]));
    for (index, plan) in plans.iter_mut().enumerate() {
        let (cell_x, cell_y) = placements[index];
        plan.cell_x = cell_x;
        plan.cell_y = cell_y;
        let source = &images[plan.key.image];
        let mut tile = source_image_to_rgba(source, "wheel")?;
        if tile.dimensions() != (plan.base_width, plan.base_height) {
            tile = image::imageops::resize(
                &tile,
                plan.base_width,
                plan.base_height,
                FilterType::Lanczos3,
            );
        }
        if plan.key.opaque {
            for pixel in tile.pixels_mut() {
                pixel.0[3] = 255;
            }
        }
        let inner_width = plan.inner_width();
        let inner_height = plan.inner_height();
        for dy in 0..plan.cell_height {
            let inner_y = (dy as i64 - i64::from(WHEEL_ATLAS_PAD))
                .clamp(0, i64::from(inner_height) - 1) as u32;
            let copy_y = inner_y / plan.base_height;
            let local_y = inner_y % plan.base_height;
            let mirror_y = plan.key.wrap_t == WrappingMode::MirroredRepeat
                && ((plan.start_y + copy_y as i32) & 1) != 0;
            let source_y = if mirror_y {
                plan.base_height - 1 - local_y
            } else {
                local_y
            };
            for dx in 0..plan.cell_width {
                let inner_x = (dx as i64 - i64::from(WHEEL_ATLAS_PAD))
                    .clamp(0, i64::from(inner_width) - 1) as u32;
                let copy_x = inner_x / plan.base_width;
                let local_x = inner_x % plan.base_width;
                let mirror_x = plan.key.wrap_s == WrappingMode::MirroredRepeat
                    && ((plan.start_x + copy_x as i32) & 1) != 0;
                let source_x = if mirror_x {
                    plan.base_width - 1 - local_x
                } else {
                    local_x
                };
                let pixel = *tile.get_pixel(source_x, source_y);
                atlas.put_pixel(cell_x + dx, cell_y + dy, pixel);
            }
        }
    }

    let texture_index = push_texture(atlas, "wheel_atlas", textures);
    for wheel in wheels.iter_mut() {
        let data = &mut wheel.data;
        for index in 0..data.mesh.uvs.len() {
            let source = data.uv_sources.get(index).copied().flatten();
            data.mesh.uvs[index] = match source {
                Some(key) => {
                    let plan = plans
                        .iter()
                        .find(|plan| plan.key == key)
                        .expect("wheel UV source tile must exist");
                    plan.map_uv(data.mesh.uvs[index], atlas_width, atlas_height)
                }
                None => white_uv,
            };
            if let Some(&color) = data.textured_colors.get(index) {
                data.mesh.colors[index] = color;
            }
        }
    }
    Ok(Some(texture_index))
}

pub(crate) fn empty_mesh() -> MeshBuffers {
    MeshBuffers {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        colors: Vec::new(),
        indices: Vec::new(),
    }
}

pub(crate) fn mesh_ref(name: &str, mesh: &MeshBuffers, material: u16) -> MeshRef {
    MeshRef {
        name: name.to_string(),
        vertex_offset: 0,
        vertex_count: mesh.positions.len() as u32,
        index_offset: 0,
        index_count: mesh.indices.len() as u32,
        material,
        bounds: bounds(mesh),
        lod: 0,
    }
}

pub(crate) fn append_primitive(
    output: &mut MeshBuffers,
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
    images: &[gltf::image::Data],
    matrix: Mat4,
    center: Option<Vec3>,
    vertex_color: Option<[f32; 3]>,
) -> Result<()> {
    if primitive.mode() != gltf::mesh::Mode::Triangles {
        bail!("only triangle primitives are supported");
    }
    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()].0));
    let positions = reader
        .read_positions()
        .context("primitive has no POSITION attribute")?
        .collect::<Vec<_>>();
    if positions.is_empty() {
        return Ok(());
    }
    let mut indices = reader
        .read_indices()
        .map(|indices| indices.into_u32().collect::<Vec<_>>())
        .unwrap_or_else(|| (0..positions.len() as u32).collect());
    indices.truncate(indices.len() / 3 * 3);
    if indices.is_empty() {
        return Ok(());
    }

    let mut normals = reader
        .read_normals()
        .map(|normals| normals.collect::<Vec<_>>())
        .unwrap_or_default();
    if normals.len() != positions.len() {
        normals = compute_normals(&positions, &indices);
    }
    let mapping = TextureMapping::from_primitive(primitive);
    let uvs = reader
        .read_tex_coords(mapping.uv_set)
        .map(|uvs| uvs.into_f32().collect::<Vec<_>>())
        .unwrap_or_default();
    let vertex_colors = reader
        .read_colors(0)
        .map(|colors| {
            colors
                .into_rgba_f32()
                .map(|color| [color[0], color[1], color[2]])
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let normal_matrix = Mat3::from_mat4(matrix).inverse().transpose();
    let base = output.positions.len() as u32;
    let offset = center.unwrap_or(Vec3::ZERO);
    let flip_winding = winding_flip_for_matrix(matrix);

    for (index, position) in positions.iter().enumerate() {
        let world = matrix.transform_point3(Vec3::from_array(*position)) - offset;
        let normal = normal_matrix * Vec3::from_array(normals[index]);
        let source_uv = uvs.get(index).copied().unwrap_or([0.0, 0.0]);
        let uv = mapping.transform_uv(source_uv);
        // The renderer samples baked textures with a Repeat sampler, so bake
        // ClampToEdge per-axis into the stored UV to preserve source wrapping.
        let stored_uv = [
            if mapping.image.is_some() && mapping.wrap_s == WrappingMode::ClampToEdge {
                uv[0].clamp(0.0, 1.0)
            } else {
                uv[0]
            },
            if mapping.image.is_some() && mapping.wrap_t == WrappingMode::ClampToEdge {
                uv[1].clamp(0.0, 1.0)
            } else {
                uv[1]
            },
        ];
        let source_color = vertex_colors.get(index).copied().unwrap_or([1.0, 1.0, 1.0]);
        output.positions.push(world.to_array());
        output.normals.push(normal.normalize_or_zero().to_array());
        output.uvs.push(stored_uv);
        output.colors.push(vertex_color.unwrap_or_else(|| {
            material_color(&primitive.material(), images, uv, &mapping, source_color)
        }));
    }
    push_triangle_indices(&mut output.indices, &indices, base, flip_winding);
    Ok(())
}

/// A negative-determinant (mirrored) node matrix reverses the geometric winding
/// of every triangle. Flip it back so faces agree with the transformed normals.
fn winding_flip_for_matrix(matrix: Mat4) -> bool {
    matrix.determinant() < 0.0
}

fn push_triangle_indices(output: &mut Vec<u32>, indices: &[u32], base: u32, flip: bool) {
    for triangle in indices.as_chunks::<3>().0 {
        output.push(base + triangle[0]);
        if flip {
            output.push(base + triangle[2]);
            output.push(base + triangle[1]);
        } else {
            output.push(base + triangle[1]);
            output.push(base + triangle[2]);
        }
    }
}

fn read_vertex_colors(
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
) -> Vec<[f32; 3]> {
    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()].0));
    reader
        .read_colors(0)
        .map(|colors| {
            colors
                .into_rgba_f32()
                .map(|color| [color[0], color[1], color[2]])
                .collect()
        })
        .unwrap_or_default()
}

fn material_color(
    material: &gltf::Material<'_>,
    images: &[gltf::image::Data],
    uv: [f32; 2],
    mapping: &TextureMapping,
    vertex_color: [f32; 3],
) -> [f32; 3] {
    let pbr = material.pbr_metallic_roughness();
    let factor = pbr.base_color_factor();
    let mut color = [factor[0], factor[1], factor[2]];
    if material.name() == Some("Body_paint") {
        color = BODY_PAINT;
    }
    // glTF COLOR_0 is a linear per-vertex multiplier on the base-colour
    // factor (and texture sample). Generic LOD fixtures use it to carry trim,
    // wheel and glass colours without any textures.
    color[0] *= vertex_color[0];
    color[1] *= vertex_color[1];
    color[2] *= vertex_color[2];
    if let Some(info) = pbr.base_color_texture() {
        if let Some(image) = images.get(info.texture().source().index()) {
            let sample = sample_image(image, uv, mapping.wrap_s, mapping.wrap_t);
            color[0] *= sample[0];
            color[1] *= sample[1];
            color[2] *= sample[2];
        }
    }
    color
}

fn wrap_texture_coord(coord: f32, mode: WrappingMode) -> f32 {
    match mode {
        WrappingMode::ClampToEdge => coord.clamp(0.0, 1.0),
        WrappingMode::Repeat => coord - coord.floor(),
        WrappingMode::MirroredRepeat => {
            let t = coord.rem_euclid(2.0);
            if t <= 1.0 {
                t
            } else {
                2.0 - t
            }
        }
    }
}

fn sample_image(
    image: &gltf::image::Data,
    uv: [f32; 2],
    wrap_s: WrappingMode,
    wrap_t: WrappingMode,
) -> [f32; 3] {
    if image.width == 0 || image.height == 0 {
        return [1.0; 3];
    }
    let wrapped_u = wrap_texture_coord(uv[0], wrap_s);
    let wrapped_v = wrap_texture_coord(uv[1], wrap_t);
    let x = ((wrapped_u * image.width as f32) as u32).min(image.width - 1);
    let y = ((wrapped_v * image.height as f32) as u32).min(image.height - 1);
    let pixel = (y * image.width + x) as usize;
    let rgb = match image.format {
        Format::R8G8B8A8 => {
            let index = pixel * 4;
            [
                image.pixels[index],
                image.pixels[index + 1],
                image.pixels[index + 2],
            ]
        }
        Format::R8G8B8 => {
            let index = pixel * 3;
            [
                image.pixels[index],
                image.pixels[index + 1],
                image.pixels[index + 2],
            ]
        }
        Format::R8G8 => {
            let index = pixel * 2;
            [image.pixels[index], image.pixels[index + 1], 0]
        }
        Format::R8 => [image.pixels[pixel]; 3],
        _ => [255; 3],
    };
    [
        srgb_to_linear(rgb[0]),
        srgb_to_linear(rgb[1]),
        srgb_to_linear(rgb[2]),
    ]
}

fn srgb_to_linear(value: u8) -> f32 {
    let value = value as f32 / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn compute_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for triangle in indices.chunks(3) {
        let a = Vec3::from_array(positions[triangle[0] as usize]);
        let b = Vec3::from_array(positions[triangle[1] as usize]);
        let c = Vec3::from_array(positions[triangle[2] as usize]);
        let normal = (b - a).cross(c - a);
        for index in triangle {
            normals[*index as usize] += normal;
        }
    }
    normals
        .into_iter()
        .map(|normal| normal.normalize_or_zero().to_array())
        .collect()
}

fn physics_from_visual(wheels: &[WheelVisual; 4]) -> Result<CarPhysics> {
    let front_z = (wheels[0].transform.translation[2] + wheels[1].transform.translation[2]) * 0.5;
    let rear_z = (wheels[2].transform.translation[2] + wheels[3].transform.translation[2]) * 0.5;
    let wheelbase = (rear_z - front_z).abs();
    let track_width = [
        (wheels[0].transform.translation[0] - wheels[1].transform.translation[0]).abs(),
        (wheels[2].transform.translation[0] - wheels[3].transform.translation[0]).abs(),
    ];
    if wheelbase <= 0.1 {
        bail!("imported wheelbase is invalid: {wheelbase}");
    }

    let mut physics_wheels = Vec::with_capacity(4);
    for (index, wheel) in wheels.iter().enumerate() {
        let label = ["FL", "FR", "RL", "RR"][index];
        let mut tire = default_tire();
        if !wheel.is_front {
            tire.friction_scale = 1.05;
        }
        physics_wheels.push(WheelPhysics {
            name: label.to_string(),
            is_front: wheel.is_front,
            is_left: wheel.is_left,
            position: wheel.transform.translation,
            radius: wheel.radius,
            width: wheel.width,
            steerable: wheel.is_front,
            driven: !wheel.is_front,
            suspension: SuspensionSpec {
                travel: 0.15,
                spring_rate: if wheel.is_front { 55_000.0 } else { 48_000.0 },
                damper_bump: if wheel.is_front { 7_000.0 } else { 6_500.0 },
                damper_rebound: if wheel.is_front { 9_000.0 } else { 8_000.0 },
                anti_roll: if wheel.is_front { 18_000.0 } else { 8_000.0 },
                ride_height: wheel.transform.translation[1],
            },
            tire,
        });
    }

    Ok(CarPhysics {
        mass: 1_270.0,
        inertia: [650.0, 1_300.0, 450.0],
        center_of_gravity: [0.0, 0.40, 0.0],
        wheelbase,
        track_width,
        wheels: physics_wheels
            .try_into()
            .map_err(|_| anyhow::anyhow!("imported car did not produce four physics wheels"))?,
        engine: EngineSpec {
            idle_rpm: 900.0,
            redline_rpm: 8_000.0,
            torque_curve: vec![
                TorquePoint {
                    rpm: 1_000.0,
                    torque_nm: 180.0,
                },
                TorquePoint {
                    rpm: 2_000.0,
                    torque_nm: 260.0,
                },
                TorquePoint {
                    rpm: 3_000.0,
                    torque_nm: 300.0,
                },
                TorquePoint {
                    rpm: 4_500.0,
                    torque_nm: 314.0,
                },
                TorquePoint {
                    rpm: 6_000.0,
                    torque_nm: 300.0,
                },
                TorquePoint {
                    rpm: 7_500.0,
                    torque_nm: 250.0,
                },
            ],
        },
        drivetrain: sim_types::DrivetrainSpec {
            gear_ratios: vec![3.483, 2.015, 1.391, 1.0, 0.719, 0.6],
            final_drive: 4.1,
            clutch_max_torque: 400.0,
            drive_layout: DriveLayout::Rear,
        },
        brakes: BrakeSpec {
            max_torque: [2_200.0, 2_200.0, 1_400.0, 1_400.0],
            bias: 0.6,
        },
        steering: SteeringSpec {
            max_angle: 0.6,
            ratio: 14.0,
            caster: 0.09,
            kingpin_inclination: 0.12,
        },
        aero: AeroSpec {
            drag_coefficient: 0.29,
            frontal_area: 1.85,
            downforce_coefficient: 0.0,
        },
    })
}

fn default_tire() -> TireSpec {
    TireSpec {
        lateral: PacejkaCoefficients {
            b: 10.0,
            c: 1.9,
            d: 1.0,
            e: 0.97,
        },
        longitudinal: PacejkaCoefficients {
            b: 12.0,
            c: 1.65,
            d: 1.0,
            e: 0.9,
        },
        relaxation_length: 0.3,
        peak_slip_ratio: 0.12,
        peak_slip_angle: 0.12,
        friction_scale: 1.0,
    }
}

#[cfg(test)]
mod steering_wheel_tests {
    use super::*;

    fn bounds() -> Aabb {
        Aabb {
            min: [-0.9, 0.0, -2.0],
            max: [0.9, 1.2, 2.0],
        }
    }

    #[test]
    fn lens_and_non_lens_light_nodes_route_to_separate_meshes() {
        assert!(is_lens_node("LOD_A_HEADLIGHT_LENS_LEFT_mm_lights"));
        assert!(is_lens_node("LOD_A_TAILLIGHT_LENS_RIGHT_mm_lights"));
        assert!(is_lens_node("LOD_A_TAILLIGHT_LENS_BOOT_mm_windows"));
        assert!(is_lens_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(is_brake_boot_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(!is_lens_node("LOD_A_MIRROR_LENS_LEFT_mm_misc"));
        assert!(!is_lens_node("LOD_A_MIRROR_GLASS_LEFT_mm_misc"));
        assert!(is_lens_node("BODY_mm_lights"));
        assert!(is_lens_node("LOD_A_BODY_mm_lights"));
        assert!(is_body_lights_node("LOD_A_BODY_mm_lights"));
        assert!(!is_body_lights_node("LOD_A_CHASSIS_mm_lights"));
        assert!(!is_body_lights_node("LOD_A_BOOT_mm_lights"));

        assert!(!is_lights_node("LOD_A_HEADLIGHT_LENS_LEFT_mm_lights"));
        assert!(!is_lights_node("LOD_A_TAILLIGHT_LENS_RIGHT_mm_lights"));
        assert!(!is_lights_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(!is_lights_node("LOD_A_TAILLIGHT_LENS_BOOT_mm_windows"));
        assert!(!is_lights_node("BODY_mm_lights"));
        assert!(!is_lights_node("LOD_A_BODY_mm_lights"));
        assert!(is_lights_node("LOD_A_CHASSIS_mm_lights"));
        assert!(is_lights_node("LOD_A_BOOT_mm_lights"));
        assert!(is_lights_node("LOD_A_REARBUMPER_mm_lights"));
        assert!(is_lights_node("LOD_A_FRONTBUMPER_mm_lights"));
        assert!(is_lights_node("LOD_A_MIRROR_LEFT_mm_lights"));
        assert!(is_lights_node("LOD_A_HOOD_mm_lights"));
        assert!(!is_lights_node("BRAKES_LEFT_mm_lights"));
        assert!(!is_lights_node("BRAKES_RIGHT_mm_lights"));
        assert!(is_lens_node("BRAKES_LEFT_mm_lights"));
        assert!(is_lens_node("BRAKES_RIGHT_mm_lights"));
        assert!(is_brake_side_node("BRAKES_LEFT_mm_lights"));
        assert!(is_brake_side_node("BRAKES_RIGHT_mm_lights"));
        assert!(is_brake_lens_node("BRAKES_LEFT_mm_lights"));
        assert!(is_brake_lens_node("BRAKES_RIGHT_mm_lights"));
        assert!(is_lights_node("SOMETHING_LIGHTS"));
        assert!(!is_lights_node("LOD_A_BODY_mm_ext"));
        assert!(!is_lights_node("LOD_A_WHEEL_mm_lights"));
        assert!(!is_lights_node("LOD_A_GLASS_FRONT_mm_lights"));
        assert!(!is_lights_node("LOD_A_INTERIOR_mm_lights"));
        assert!(!is_lights_node("LOD_A_STEERING_WHEEL_mm_lights"));

        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.glb");
        let visual = import_car(&path).expect("mercedes GLB import").visual;
        let lights_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_lights")
            .expect("mercedes non-lens lights nodes must route to body_lights");
        let lens_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_lens")
            .expect("mercedes lens nodes must route to body_lens");
        let lights_material = &visual.materials[visual.meshes[lights_index].material as usize];
        let lens_material = &visual.materials[visual.meshes[lens_index].material as usize];
        assert_eq!(lights_material.name, "imported_lights");
        assert_eq!(lens_material.name, "imported_lens");
        assert_eq!(lens_material.base_color, [1.0, 1.0, 1.0, 1.0]);
        assert!(!lens_material.outline);
        let lights_texture = lights_material
            .base_color_texture
            .expect("Mercedes lights must bake its source atlas as a texture");
        let lens_texture = lens_material
            .base_color_texture
            .expect("Mercedes lens must bake its source atlas as a texture");
        assert_eq!(
            lights_texture, lens_texture,
            "lens and non-lens lights sharing a source atlas must share one texture ref"
        );
        assert!(
            visual.textures.get(lens_texture as usize).is_some(),
            "Mercedes lens material texture index must reference CarVisual.textures"
        );

        let lights = &visual.mesh_buffers[lights_index];
        let lens = &visual.mesh_buffers[lens_index];
        assert!(!lights.positions.is_empty());
        assert!(!lens.positions.is_empty());
        for mesh in [lights, lens] {
            assert_eq!(mesh.positions.len(), mesh.colors.len());
            assert_eq!(mesh.positions.len(), mesh.uvs.len());
        }
        let lens_colors = lens
            .colors
            .iter()
            .filter(|color| {
                color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8
            })
            .count();
        assert!(
            lens_colors > 0,
            "body_lens must preserve the red-dominant lens vertex colours"
        );
        assert!(
            lens.colors
                .iter()
                .any(|color| color[0] > 0.2 && color[1] > 0.1),
            "body_lens must preserve brighter orange lens vertex colours, not flatten to white"
        );

        let body_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body")
            .expect("body mesh");
        assert_ne!(body_index, lights_index);
        assert_ne!(body_index, lens_index);
        let body = &visual.mesh_buffers[body_index];
        let paint_vertices = body
            .colors
            .iter()
            .filter(|color| {
                color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8
            })
            .count();
        assert!(
            paint_vertices * 5 >= body.colors.len(),
            "body paint vertices must remain separate and satisfy is_recolorable"
        );
    }

    fn scene_nodes<'a>(scene: &'a gltf::Scene<'a>) -> Vec<gltf::Node<'a>> {
        let mut nodes = Vec::new();
        let mut stack = scene.nodes().collect::<Vec<_>>();
        while let Some(node) = stack.pop() {
            let children = node.children().collect::<Vec<_>>();
            stack.extend(children);
            nodes.push(node);
        }
        nodes
    }

    fn primitive_vertex_count(
        primitive: &gltf::Primitive<'_>,
        buffers: &[gltf::buffer::Data],
    ) -> usize {
        primitive
            .reader(|buffer| Some(&buffers[buffer.index()].0))
            .read_positions()
            .map(|positions| positions.count())
            .unwrap_or(0)
    }

    #[test]
    fn lens_nodes_classify_by_material_and_route_to_body_lens() {
        assert!(is_lens_node("LOD_A_TAILLIGHT_LENS_BOOT_mm_windows"));
        assert!(!is_lights_node("LOD_A_TAILLIGHT_LENS_BOOT_mm_windows"));
        assert!(is_lens_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(is_brake_boot_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(!is_lights_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(!is_lens_node("LOD_A_MIRROR_LENS_LEFT_mm_misc"));
        assert!(!is_lens_node("LOD_A_GLASS_FRONT_mm_windows"));
        assert!(!is_lens_node("LOD_A_MIRROR_GLASS_LEFT_mm_misc"));
        assert!(!is_lights_node("LOD_A_GLASS_FRONT_mm_windows"));
        assert!(!is_lights_node("LOD_A_MIRROR_GLASS_LEFT_mm_misc"));
        assert!(is_lens_node("BODY_mm_lights"));
        assert!(!is_lights_node("BODY_mm_lights"));
        assert!(is_lights_node("LOD_A_HOOD_mm_lights"));
        assert!(is_lights_node("LOD_A_CHASSIS_mm_lights"));
        assert!(is_lights_node("LOD_A_BOOT_mm_lights"));
        assert!(is_lights_node("LOD_A_FRONTBUMPER_mm_lights"));
        assert!(is_lights_node("LOD_A_REARBUMPER_mm_lights"));
        assert!(is_lights_node("LOD_A_MIRROR_LEFT_mm_lights"));

        assert!(is_glass_lens_material(
            Some("Vehicle_Exterior_mm_windows"),
            false
        ));
        assert!(!is_glass_lens_material(
            Some("Vehicle_Exterior_mm_windows"),
            true
        ));
        assert!(!is_glass_lens_material(
            Some("Vehicle_Exterior_mm_lights"),
            false
        ));
        assert!(is_glass_split_primitive(
            "LOD_A_HEADLIGHT_LENS_LEFT_mm_windows",
            Some("Vehicle_Exterior_mm_windows"),
            false
        ));
        assert!(
            is_glass_split_primitive(
                "LOD_A_HEADLIGHT_LENS_LEFT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                true
            ),
            "textured windows headlight lens covers must join body_glass"
        );
        assert_eq!(
            lens_glass_vertex_color("LOD_A_HEADLIGHT_LENS_LEFT_mm_windows"),
            Some(HEADLIGHT_LENS_GLASS_COLOR)
        );
        assert!(
            !is_glass_split_primitive(
                "LOD_A_TAILLIGHT_LENS_LEFT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                true
            ),
            "textured windows taillight lenses must stay in body_lens"
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_TAILLIGHT_LENS_LEFT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                true
            ),
            None
        );
        assert!(
            !is_glass_split_primitive(
                "LOD_A_TAILLIGHT_LENS_BOOT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                true
            ),
            "boot-lid lens strip must route to body_lens, not body_glass"
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_TAILLIGHT_LENS_BOOT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                true
            ),
            None
        );
        assert!(
            !is_glass_split_primitive(
                "LOD_A_TAILLIGHT_LENS_LEFT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                false
            ),
            "blank taillight lens covers must route to body_lens, not body_glass"
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_TAILLIGHT_LENS_LEFT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                false
            ),
            Some(TAILLIGHT_LENS_LIGHT_COLOR)
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_BRAKES_BOOT_mm_lights",
                Some("Vehicle_Exterior_mm_lights"),
                true
            ),
            Some(TAILLIGHT_LENS_LIGHT_COLOR)
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_BRAKES_LEFT_mm_lights",
                Some("Vehicle_Exterior_mm_lights"),
                true
            ),
            Some(TAILLIGHT_LENS_LIGHT_COLOR)
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_BRAKES_RIGHT_mm_lights",
                Some("Vehicle_Exterior_mm_lights"),
                true
            ),
            Some(TAILLIGHT_LENS_LIGHT_COLOR)
        );
        assert_eq!(
            lens_light_vertex_color(
                "LOD_A_HEADLIGHT_LENS_LEFT_mm_windows",
                Some("Vehicle_Exterior_mm_windows"),
                false
            ),
            None
        );
        assert!(!is_glass_split_primitive(
            "LOD_A_HEADLIGHT_LENS_LEFT_mm_lights",
            Some("Vehicle_Exterior_mm_lights"),
            false
        ));
        assert!(
            !is_glass_split_primitive(
                "LOD_A_HEADLIGHT_LENS_LEFT_mm_lights",
                Some("Vehicle_Exterior_mm_lights"),
                true
            ),
            "lights-material headlight lenses must stay in body_lens"
        );
        assert!(!is_glass_split_primitive(
            "LOD_A_MIRROR_GLASS_LEFT_mm_misc",
            Some("Vehicle_Exterior_mm_windows"),
            false
        ));

        for car in [
            "mercedes-190e-evo2",
            "shelby-gt500",
            "honda-s2000-gt",
            "renault-clio-cup",
            "lotus-3-eleven",
        ] {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../fixtures/cars/{car}/{car}.glb"));
            let (document, buffers, _images) =
                gltf::import(&path).expect("fixture GLB import for lens check");
            let scene = document
                .default_scene()
                .or_else(|| document.scenes().next())
                .expect("fixture scene");
            let nodes = scene_nodes(&scene);
            let mut expected_lights_vertices = 0usize;
            let mut expected_lens_vertices = 0usize;
            let mut expected_glass_vertices = 0usize;
            let mut expected_clio_headlight_vertices = 0usize;
            for node in &nodes {
                let name = node.name().unwrap_or("").to_string();
                let upper = name.to_ascii_uppercase();
                let Some(mesh) = node.mesh() else {
                    continue;
                };
                if is_steering_wheel_node(&name)
                    || upper.contains("WHEEL")
                    || upper.contains("LOGO")
                    || upper.contains("DASHBOARD")
                    || is_cabin_node(&name)
                    || mesh_has_wheel_material(&mesh)
                    || is_wheel_assembly_part(&name)
                {
                    continue;
                }
                let lens_node = is_lens_node(&name);
                for primitive in mesh.primitives() {
                    let material = primitive.material();
                    let material_name = material.name();
                    let has_texture = has_base_color_texture(&material);
                    let count = primitive_vertex_count(&primitive, &buffers);
                    let lens_glass = is_glass_split_primitive(&name, material_name, has_texture);
                    if lens_node {
                        if is_brake_lens_node(&name) {
                            if is_brake_boot_node(&name) {
                                assert!(
                                    material_name.is_some_and(|name| name.ends_with("_mm_lights")),
                                    "{car} {name} high brake lamp must start on the lights material"
                                );
                            }
                            assert!(
                                !lens_glass,
                                "{car} {name} brake lamp must route to body_lens"
                            );
                            assert_eq!(
                                lens_light_vertex_color(&name, material_name, has_texture),
                                Some(TAILLIGHT_LENS_LIGHT_COLOR),
                                "{car} {name} brake lamp must override to opaque red"
                            );
                        } else if is_body_lights_node(&name) {
                            assert!(
                                has_texture,
                                "{car} {name} must sample its textured lights atlas"
                            );
                            assert!(
                                !lens_glass,
                                "{car} {name} body lights must stay in body_lens"
                            );
                        } else if car == "renault-clio-cup" {
                            assert!(
                                material_name.is_some_and(|name| name.ends_with("_mm_windows")),
                                "Clio lens must keep its car_windows material: {material_name:?}"
                            );
                            assert!(
                                has_texture,
                                "Clio lens must sample its textured car_windows colours"
                            );
                            if upper.contains("HEADLIGHT") {
                                assert!(
                                    lens_glass,
                                    "Clio headlight lens cover must join body_glass"
                                );
                                assert_eq!(
                                    lens_glass_vertex_color(&name),
                                    Some(HEADLIGHT_LENS_GLASS_COLOR),
                                    "Clio headlight lens must use the light headlight tint"
                                );
                                expected_clio_headlight_vertices += count;
                            } else {
                                assert!(
                                    !lens_glass,
                                    "Clio taillight lens colours must stay in body_lens"
                                );
                            }
                        } else if upper.contains("_MM_WINDOWS") {
                            assert!(
                                material_name.is_some_and(|name| name.ends_with("_mm_windows")),
                                "{car} {name} must use the restored blank windows material"
                            );
                            assert!(
                                !has_texture,
                                "{car} {name} lens cover must not sample a lights texture"
                            );
                            if is_taillight_lens_node(&name) {
                                assert!(
                                    !lens_glass,
                                    "{car} {name} blank taillight lens must route to body_lens"
                                );
                            } else {
                                assert!(
                                    lens_glass,
                                    "{car} {name} clear lens cover must join body_glass"
                                );
                            }
                        } else {
                            assert!(
                                has_texture,
                                "{car} {name} lens must sample a source lights texture: {material_name:?}"
                            );
                            if car == "lotus-3-eleven" {
                                assert!(
                                    material_name.is_some_and(|name| name.ends_with("_mm_lights")),
                                    "{car} {name} must sample the lights material: {material_name:?}"
                                );
                            }
                            assert!(
                                !lens_glass,
                                "{car} {name} coloured lens must stay in body_lens"
                            );
                        }
                    }
                    if lens_glass {
                        expected_glass_vertices += count;
                    } else if lens_node {
                        expected_lens_vertices += count;
                    } else if is_lights_node(&name) {
                        expected_lights_vertices += count;
                    }
                }
            }
            assert!(
                expected_lens_vertices > 0,
                "{car} has lens geometry routed to body_lens"
            );

            let visual = import_car(&path).expect("fixture import").visual;
            let lens_indices = visual
                .meshes
                .iter()
                .enumerate()
                .filter(|(_, mesh)| mesh.name == "body_lens" || mesh.name.starts_with("body_lens_"))
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            let lights_indices = visual
                .meshes
                .iter()
                .enumerate()
                .filter(|(_, mesh)| {
                    mesh.name == "body_lights" || mesh.name.starts_with("body_lights_")
                })
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            let expected_lens_groups = if car == "renault-clio-cup" { 3 } else { 2 };
            let expected_lights_groups = match car {
                "shelby-gt500" => 0,
                _ => 1,
            };
            assert_eq!(
                lens_indices.len(),
                expected_lens_groups,
                "{car} lens texture groups"
            );
            assert_eq!(
                lights_indices.len(),
                expected_lights_groups,
                "{car} non-lens lights texture groups"
            );
            let glass_index = visual
                .meshes
                .iter()
                .position(|mesh| mesh.name == "body_glass")
                .expect("body_glass mesh");
            let total_lens_vertices: usize = lens_indices
                .iter()
                .map(|&index| visual.mesh_buffers[index].positions.len())
                .sum();
            let total_lights_vertices: usize = lights_indices
                .iter()
                .map(|&index| visual.mesh_buffers[index].positions.len())
                .sum();
            assert_eq!(
                total_lens_vertices, expected_lens_vertices,
                "{car} body_lens must contain exactly the lens nodes"
            );
            assert_eq!(
                total_lights_vertices, expected_lights_vertices,
                "{car} body_lights must contain exactly the non-lens lights nodes"
            );
            assert_eq!(
                visual.mesh_buffers[glass_index].positions.len(),
                expected_glass_vertices,
                "{car} body_glass must contain windows and clear headlight lens covers"
            );
            if car == "renault-clio-cup" {
                let glass_headlight = visual.mesh_buffers[glass_index]
                    .colors
                    .iter()
                    .filter(|&&color| color == HEADLIGHT_LENS_GLASS_COLOR)
                    .count();
                assert!(
                    expected_clio_headlight_vertices > 0,
                    "Clio must have headlight lens geometry"
                );
                assert_eq!(
                    glass_headlight, expected_clio_headlight_vertices,
                    "Clio headlight lens vertices must join body_glass with the light tint"
                );
            }
            for &index in lens_indices.iter().chain(lights_indices.iter()) {
                let mesh = &visual.mesh_buffers[index];
                assert_eq!(mesh.positions.len(), mesh.colors.len());
                assert_eq!(mesh.positions.len(), mesh.uvs.len());
            }

            let lens_index = lens_indices[0];
            let lens_material = &visual.materials[visual.meshes[lens_index].material as usize];
            assert_eq!(lens_material.name, "imported_lens");
            assert_eq!(lens_material.base_color, [1.0, 1.0, 1.0, 1.0]);
            assert!(!lens_material.outline);

            if car == "honda-s2000-gt" {
                // BODY_mm_lights creates a textured lights-atlas lens group
                // sorted before the untextured blank taillight/brake group.
                let lens_texture = lens_material
                    .base_color_texture
                    .expect("S2000 BODY_mm_lights lens group must reference the lights atlas");
                assert!(visual.textures.get(lens_texture as usize).is_some());
                assert_eq!(visual.meshes[lens_indices[1]].name, "body_lens_2");
                let red_lens_material =
                    &visual.materials[visual.meshes[lens_indices[1]].material as usize];
                assert_eq!(red_lens_material.name, "imported_lens_2");
                assert!(
                    red_lens_material.base_color_texture.is_none(),
                    "S2000 blank taillight lens group must not sample the lights atlas"
                );
                assert!(
                    visual.mesh_buffers[lens_indices[1]]
                        .colors
                        .iter()
                        .all(|color| *color == TAILLIGHT_LENS_LIGHT_COLOR),
                    "S2000 blank taillight lens must carry the opaque red light vertex colour"
                );
                let lights_index = lights_indices[0];
                let lights_material =
                    &visual.materials[visual.meshes[lights_index].material as usize];
                assert_eq!(lights_material.name, "imported_lights");
                assert!(!lights_material.outline);
                assert_eq!(
                    lights_material.base_color_texture,
                    Some(lens_texture),
                    "S2000 body lens and static lights share the lights atlas"
                );
            } else if car == "renault-clio-cup" {
                let lens_texture = lens_material
                    .base_color_texture
                    .expect("Clio body_lens must reference the car_windows atlas");
                assert!(visual.textures.get(lens_texture as usize).is_some());
                let lights_index = lights_indices[0];
                let lights_material =
                    &visual.materials[visual.meshes[lights_index].material as usize];
                assert_eq!(lights_material.name, "imported_lights");
                assert!(!lights_material.outline);
                let lights_texture = lights_material
                    .base_color_texture
                    .expect("Clio lights atlas must reference a texture");
                assert!(visual.textures.get(lights_texture as usize).is_some());
                assert_ne!(
                    lens_texture, lights_texture,
                    "Clio lens (car_windows) and non-lens lights atlases must be distinct"
                );
                let lens = &visual.mesh_buffers[lens_index];
                assert!(
                    lens.colors.iter().any(|color| {
                        color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8
                    }),
                    "Clio body_lens must keep the red car_windows side-lens colours"
                );
                let is_brake = |color: &[f32; 3]| {
                    color[0] > 0.015 && color[0] > color[1] * 1.35 && color[0] > color[2] * 1.35
                };
                let is_reverse = |color: &[f32; 3]| {
                    if is_brake(color) {
                        return false;
                    }
                    let max = color[0].max(color[1]).max(color[2]);
                    let min = color[0].min(color[1]).min(color[2]);
                    max - min < 0.12 && color[0] > 0.012
                };
                let boot_colors: Vec<[f32; 3]> = lens
                    .positions
                    .iter()
                    .zip(lens.colors.iter())
                    .filter(|(position, _)| {
                        position[0].abs() >= 0.39
                            && position[0].abs() <= 0.56
                            && position[1] >= 0.845
                            && position[1] <= 0.965
                            && position[2] >= 1.82
                            && position[2] <= 1.91
                    })
                    .map(|(_, color)| *color)
                    .collect();
                assert!(
                    boot_colors.iter().any(is_brake),
                    "Clio TAILLIGHT_LENS_BOOT strip must route into body_lens with red brake colours"
                );
                assert!(
                    boot_colors.iter().any(is_reverse),
                    "Clio TAILLIGHT_LENS_BOOT strip must route into body_lens with teal reverse colours"
                );

                // BODY_mm_lights joins a textured body_lens group on the
                // lights atlas (body_lens_2), so its neutral-grey reverse and
                // dark-red brake triangles split in the renderer.
                let body_lights_lens_index = lens_indices[1];
                assert_eq!(visual.meshes[body_lights_lens_index].name, "body_lens_2");
                let body_lights_lens_material =
                    &visual.materials[visual.meshes[body_lights_lens_index].material as usize];
                assert_eq!(body_lights_lens_material.name, "imported_lens_2");
                assert_eq!(
                    body_lights_lens_material.base_color_texture,
                    Some(lights_texture),
                    "Clio BODY_mm_lights lens group must use the lights atlas"
                );

                // The high-mounted BRAKES_BOOT lamp is an untextured opaque red
                // brake lens in body_lens_3.
                let brake_index = lens_indices[2];
                assert_eq!(visual.meshes[brake_index].name, "body_lens_3");
                let brake_material =
                    &visual.materials[visual.meshes[brake_index].material as usize];
                assert_eq!(brake_material.name, "imported_lens_3");
                assert!(brake_material.base_color_texture.is_none());
                assert!(
                    visual.mesh_buffers[brake_index]
                        .colors
                        .iter()
                        .all(|color| *color == TAILLIGHT_LENS_LIGHT_COLOR),
                    "Clio high brake lamp must carry the opaque red light vertex colour"
                );
            } else {
                let lens_texture = lens_material
                    .base_color_texture
                    .expect("textured body_lens must reference a texture");
                assert!(visual.textures.get(lens_texture as usize).is_some());
                if car == "shelby-gt500" {
                    assert!(
                        lights_indices.is_empty(),
                        "Shelby has no non-lens lights nodes after BODY_mm_lights routes to body_lens"
                    );
                } else {
                    let lights_index = lights_indices[0];
                    let lights_material =
                        &visual.materials[visual.meshes[lights_index].material as usize];
                    assert_eq!(lights_material.name, "imported_lights");
                    assert!(!lights_material.outline);
                    let lights_texture = lights_material
                        .base_color_texture
                        .expect("textured body_lights must reference a texture");
                    assert!(visual.textures.get(lights_texture as usize).is_some());
                    assert_eq!(
                        lens_texture, lights_texture,
                        "{car} lens and non-lens lights share one source atlas texture ref"
                    );
                }
                assert!(
                    visual.mesh_buffers[lens_index]
                        .colors
                        .iter()
                        .any(|color| { color[0] > 0.2 && color[1] > 0.1 }),
                    "{car} body_lens must preserve visible lens colours"
                );

                // Per-side BRAKES_LEFT/RIGHT lamps join the untextured opaque
                // red brake lens group (body_lens_2).
                let brake_index = lens_indices[1];
                assert_eq!(visual.meshes[brake_index].name, "body_lens_2");
                let brake_material =
                    &visual.materials[visual.meshes[brake_index].material as usize];
                assert_eq!(brake_material.name, "imported_lens_2");
                assert!(brake_material.base_color_texture.is_none());
                let brake = &visual.mesh_buffers[brake_index];
                assert!(!brake.positions.is_empty());
                assert!(
                    brake
                        .colors
                        .iter()
                        .all(|color| *color == TAILLIGHT_LENS_LIGHT_COLOR),
                    "{car} side brake lamps must carry the opaque red light vertex colour"
                );
            }
        }
    }

    #[test]
    fn brakes_left_and_right_route_to_opaque_red_body_lens() {
        assert!(is_brake_side_node("LOD_A_BRAKES_LEFT_mm_lights"));
        assert!(is_brake_side_node("LOD_A_BRAKES_RIGHT_mm_lights"));
        assert!(!is_brake_side_node("LOD_A_BRAKES_BOOT_mm_lights"));
        assert!(!is_brake_side_node("LOD_A_BRAKE_CALIPER_REAR_LEFT_mm_misc"));
        assert!(is_lens_node("LOD_A_BRAKES_LEFT_mm_lights"));
        assert!(is_lens_node("LOD_A_BRAKES_RIGHT_mm_lights"));
        assert!(!is_lights_node("LOD_A_BRAKES_LEFT_mm_lights"));
        assert!(!is_lights_node("LOD_A_BRAKES_RIGHT_mm_lights"));

        for car in [
            "mercedes-190e-evo2",
            "shelby-gt500",
            "honda-s2000-gt",
            "renault-clio-cup",
            "lotus-3-eleven",
        ] {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../fixtures/cars/{car}/{car}.glb"));
            let (document, buffers, _images) =
                gltf::import(&path).expect("fixture GLB import for side brake check");
            let scene = document
                .default_scene()
                .or_else(|| document.scenes().next())
                .expect("fixture scene");
            let mut side_vertices = 0usize;
            let mut left_vertices = 0usize;
            let mut right_vertices = 0usize;
            let mut expected_red_vertices = 0usize;
            for node in scene_nodes(&scene) {
                let name = node.name().unwrap_or("").to_string();
                let upper = name.to_ascii_uppercase();
                let Some(mesh) = node.mesh() else {
                    continue;
                };
                if is_steering_wheel_node(&name)
                    || upper.contains("WHEEL")
                    || upper.contains("LOGO")
                    || upper.contains("DASHBOARD")
                    || is_cabin_node(&name)
                    || mesh_has_wheel_material(&mesh)
                    || is_wheel_assembly_part(&name)
                {
                    continue;
                }
                for primitive in mesh.primitives() {
                    let material = primitive.material();
                    let material_name = material.name();
                    let has_texture = has_base_color_texture(&material);
                    let count = primitive_vertex_count(&primitive, &buffers);
                    if is_brake_side_node(&name) {
                        assert!(
                            !is_glass_split_primitive(&name, material_name, has_texture),
                            "{car} {name} side brake lamp must not route to body_glass"
                        );
                        assert_eq!(
                            lens_light_vertex_color(&name, material_name, has_texture),
                            Some(TAILLIGHT_LENS_LIGHT_COLOR),
                            "{car} {name} side brake lamp must override to opaque red"
                        );
                        side_vertices += count;
                        if upper.contains("BRAKES_LEFT") {
                            left_vertices += count;
                        }
                        if upper.contains("BRAKES_RIGHT") {
                            right_vertices += count;
                        }
                    }
                    if is_brake_lens_node(&name)
                        || (is_taillight_lens_node(&name)
                            && is_glass_lens_material(material_name, has_texture))
                    {
                        expected_red_vertices += count;
                    }
                }
            }
            assert!(
                side_vertices > 0,
                "{car} must have BRAKES_LEFT/RIGHT geometry"
            );
            assert!(
                left_vertices > 0 && right_vertices > 0,
                "{car} must have both BRAKES_LEFT and BRAKES_RIGHT geometry"
            );

            let visual = import_car(&path).expect("fixture import").visual;
            let untextured_lens = visual
                .meshes
                .iter()
                .enumerate()
                .filter(|(index, mesh)| {
                    (mesh.name == "body_lens" || mesh.name.starts_with("body_lens_"))
                        && visual.materials[mesh.material as usize]
                            .base_color_texture
                            .is_none()
                        && !visual.mesh_buffers[*index].positions.is_empty()
                })
                .collect::<Vec<_>>();
            assert_eq!(
                untextured_lens.len(),
                1,
                "{car} brake lamps must share one untextured body_lens group"
            );
            let brake_index = untextured_lens[0].0;
            let brake = &visual.mesh_buffers[brake_index];
            assert!(
                brake.positions.len() >= side_vertices,
                "{car} untextured body_lens group must include side brake lamp vertices"
            );
            assert_eq!(
                brake.positions.len(),
                expected_red_vertices,
                "{car} untextured body_lens group must hold exactly the red brake lens vertices"
            );
            assert!(
                brake
                    .colors
                    .iter()
                    .all(|color| *color == TAILLIGHT_LENS_LIGHT_COLOR),
                "{car} side brake lamps must be opaque red in body_lens"
            );
        }
    }

    #[test]
    fn glass_lens_covers_are_tinted_by_role_and_windows_stay_dark() {
        fn close(a: [f32; 3], b: [f32; 3]) -> bool {
            a.iter()
                .zip(b.iter())
                .all(|(lhs, rhs)| (lhs - rhs).abs() < 1e-6)
        }

        for car in ["honda-s2000-gt", "lotus-3-eleven"] {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../fixtures/cars/{car}/{car}.glb"));
            let (document, buffers, _images) =
                gltf::import(&path).expect("fixture GLB import for lens tint check");
            let scene = document
                .default_scene()
                .or_else(|| document.scenes().next())
                .expect("fixture scene");
            let mut expected_headlight = 0usize;
            let mut expected_windows = 0usize;
            for node in &scene_nodes(&scene) {
                let name = node.name().unwrap_or("").to_string();
                let upper = name.to_ascii_uppercase();
                let Some(mesh) = node.mesh() else {
                    continue;
                };
                if is_steering_wheel_node(&name)
                    || upper.contains("WHEEL")
                    || upper.contains("LOGO")
                    || upper.contains("DASHBOARD")
                    || is_cabin_node(&name)
                    || mesh_has_wheel_material(&mesh)
                    || is_wheel_assembly_part(&name)
                {
                    continue;
                }
                for primitive in mesh.primitives() {
                    let material = primitive.material();
                    let material_name = material.name();
                    if !is_glass_split_primitive(
                        &name,
                        material_name,
                        has_base_color_texture(&material),
                    ) {
                        continue;
                    }
                    let count = primitive_vertex_count(&primitive, &buffers);
                    if is_lens_node(&name) {
                        assert!(
                            upper.contains("HEADLIGHT"),
                            "{car} {name} blank taillight lens must not join body_glass"
                        );
                        expected_headlight += count;
                    } else {
                        expected_windows += count;
                    }
                }
            }

            let visual = import_car(&path).expect("fixture import").visual;
            let glass_index = visual
                .meshes
                .iter()
                .position(|mesh| mesh.name == "body_glass")
                .expect("body_glass mesh");
            let glass = &visual.mesh_buffers[glass_index];
            let headlight = glass
                .colors
                .iter()
                .filter(|color| close(**color, HEADLIGHT_LENS_GLASS_COLOR))
                .count();
            let windows = glass
                .colors
                .iter()
                .filter(|color| close(**color, IMPORTED_GLASS_COLOR))
                .count();

            assert!(
                expected_headlight > 0,
                "{car} headlight lens covers must join body_glass"
            );
            assert!(
                expected_windows > 0,
                "{car} regular windows must join body_glass"
            );
            assert_eq!(
                headlight, expected_headlight,
                "{car} headlight lens glass vertices must use the light lens tint"
            );
            assert_eq!(
                windows, expected_windows,
                "{car} regular window glass must keep the standard dark glass colour"
            );
            assert_eq!(
                headlight + windows,
                glass.colors.len(),
                "{car} body_glass vertex colours must be fully accounted for"
            );
            let material = &visual.materials[visual.meshes[glass_index].material as usize];
            assert_eq!(material.name, "imported_glass");
            assert_eq!(material.base_color[3], 0.32);
        }
    }

    #[test]
    fn blank_taillight_lens_routes_to_body_lens_red_and_headlight_stays_glass() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/cars/honda-s2000-gt/honda-s2000-gt.glb");
        let (document, buffers, _images) =
            gltf::import(&path).expect("s2000 GLB import for taillight routing");
        let scene = document
            .default_scene()
            .or_else(|| document.scenes().next())
            .expect("s2000 scene");
        let mut expected_lens_vertices = 0usize;
        let mut expected_headlight_vertices = 0usize;
        for node in &scene_nodes(&scene) {
            let name = node.name().unwrap_or("").to_string();
            let upper = name.to_ascii_uppercase();
            let Some(mesh) = node.mesh() else {
                continue;
            };
            if is_steering_wheel_node(&name)
                || upper.contains("WHEEL")
                || upper.contains("LOGO")
                || upper.contains("DASHBOARD")
                || is_cabin_node(&name)
                || mesh_has_wheel_material(&mesh)
                || is_wheel_assembly_part(&name)
            {
                continue;
            }
            for primitive in mesh.primitives() {
                let material = primitive.material();
                let material_name = material.name();
                let has_texture = has_base_color_texture(&material);
                let blank_windows = is_glass_lens_material(material_name, has_texture);
                let count = primitive_vertex_count(&primitive, &buffers);
                if (is_taillight_lens_node(&name) && blank_windows) || is_brake_lens_node(&name) {
                    assert!(
                        !is_glass_split_primitive(&name, material_name, has_texture),
                        "S2000 {name} red brake lens must not route to body_glass"
                    );
                    assert_eq!(
                        lens_light_vertex_color(&name, material_name, has_texture),
                        Some(TAILLIGHT_LENS_LIGHT_COLOR),
                        "S2000 {name} must carry the opaque red light vertex colour"
                    );
                    expected_lens_vertices += count;
                }
                if is_lens_node(&name) && upper.contains("HEADLIGHT") && blank_windows {
                    assert!(
                        is_glass_split_primitive(&name, material_name, has_texture),
                        "S2000 {name} headlight lens must stay in body_glass"
                    );
                    expected_headlight_vertices += count;
                }
            }
        }
        assert!(
            expected_lens_vertices > 0,
            "S2000 must have red taillight/brake lens geometry"
        );
        assert!(
            expected_headlight_vertices > 0,
            "S2000 must have blank headlight lens geometry"
        );

        let visual = import_car(&path).expect("s2000 import").visual;
        let lens_index = visual
            .meshes
            .iter()
            .enumerate()
            .position(|(index, mesh)| {
                (mesh.name == "body_lens" || mesh.name.starts_with("body_lens_"))
                    && visual.materials[visual.meshes[index].material as usize]
                        .base_color_texture
                        .is_none()
            })
            .expect("S2000 blank taillight lens must create an untextured body_lens group");
        assert_eq!(visual.meshes[lens_index].name, "body_lens_2");
        let lens_material = &visual.materials[visual.meshes[lens_index].material as usize];
        assert_eq!(lens_material.name, "imported_lens_2");
        assert!(
            lens_material.base_color_texture.is_none(),
            "S2000 blank lens group must not sample the textured lights atlas"
        );
        let lens = &visual.mesh_buffers[lens_index];
        assert_eq!(
            lens.positions.len(),
            expected_lens_vertices,
            "S2000 untextured body_lens group must hold exactly the red taillight and brake lamp lens vertices"
        );
        assert!(
            lens.colors
                .iter()
                .all(|color| *color == TAILLIGHT_LENS_LIGHT_COLOR),
            "S2000 blank taillight lens must carry the opaque red light vertex colour"
        );
        let red_triangles = lens
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|triangle| {
                triangle.iter().all(|&vertex| {
                    let color = lens.colors[vertex as usize];
                    color[0] > 0.12
                        && color[0] > color[1] * 1.5
                        && color[1] > color[2] * 1.1
                        && color[1] < 0.35
                })
            })
            .count();
        assert!(
            red_triangles > 0,
            "S2000 taillight lens triangles must qualify for the brake-light split"
        );

        // BODY_mm_lights now joins a textured body_lens group on the lights
        // atlas instead of the static body_lights mesh.
        let body_lens_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_lens")
            .expect("S2000 textured body_lens lights-atlas group");
        let body_lens_material =
            &visual.materials[visual.meshes[body_lens_index].material as usize];
        assert_eq!(body_lens_material.name, "imported_lens");
        assert!(
            body_lens_material.base_color_texture.is_some(),
            "S2000 BODY_mm_lights body_lens group must keep its lights texture"
        );
        let atlas_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_lights")
            .expect("S2000 textured body_lights atlas");
        assert!(
            visual.materials[visual.meshes[atlas_index].material as usize]
                .base_color_texture
                .is_some(),
            "S2000 textured body_lights atlas must keep its texture"
        );

        let glass_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_glass")
            .expect("s2000 body_glass mesh");
        let glass = &visual.mesh_buffers[glass_index];
        let glass_headlight = glass
            .colors
            .iter()
            .filter(|&&color| color == HEADLIGHT_LENS_GLASS_COLOR)
            .count();
        assert_eq!(
            glass_headlight, expected_headlight_vertices,
            "S2000 headlight lens covers must stay in body_glass with the light tint"
        );
        assert!(
            glass
                .colors
                .iter()
                .all(|color| !(*color == TAILLIGHT_LENS_LIGHT_COLOR)),
            "S2000 taillight lens must not remain tinted red in body_glass"
        );
    }

    #[test]
    fn textured_lights_and_lenses_preserve_uvs_and_source_vertex_colours() {
        let s2000_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/cars/honda-s2000-gt/honda-s2000-gt.glb");
        let s2000 = import_car(&s2000_path).expect("s2000 GLB import").visual;
        let lights_index = s2000
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_lights")
            .expect("s2000 body_lights mesh");
        let lights_material = &s2000.materials[s2000.meshes[lights_index].material as usize];
        assert_eq!(lights_material.name, "imported_lights");
        assert!(
            lights_material.base_color_texture.is_some(),
            "s2000 body_lights must reference a baked lights texture"
        );
        let lights = &s2000.mesh_buffers[lights_index];
        assert_eq!(lights.positions.len(), lights.uvs.len());
        assert!(
            lights.uvs.iter().any(|uv| uv[0] != 0.0 || uv[1] != 0.0),
            "s2000 body_lights must keep its source UVs"
        );
        assert!(
            lights.colors.iter().any(|color| *color != [1.0, 1.0, 1.0]),
            "textured body_lights buffers must keep sampled source colours"
        );

        let clio_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/cars/renault-clio-cup/renault-clio-cup.glb");
        let clio = import_car(&clio_path).expect("clio GLB import").visual;
        let mesh_index = |name: &str| {
            clio.meshes
                .iter()
                .position(|mesh| mesh.name == name)
                .unwrap_or_else(|| panic!("Clio {name} mesh"))
        };
        let lens_index = mesh_index("body_lens");
        let body_lights_lens_index = mesh_index("body_lens_2");
        let brake_index = mesh_index("body_lens_3");
        let lights_index = mesh_index("body_lights");
        let mut texture_indices = Vec::new();
        for (expected_material, mesh_index) in [
            ("imported_lights", lights_index),
            ("imported_lens", lens_index),
            ("imported_lens_2", body_lights_lens_index),
        ] {
            let material = &clio.materials[clio.meshes[mesh_index].material as usize];
            assert_eq!(material.name, expected_material);
            assert_eq!(material.base_color, [1.0, 1.0, 1.0, 1.0]);
            assert!(!material.outline);
            let texture = material
                .base_color_texture
                .expect("clio textured lights/lens group must reference its source texture");
            texture_indices.push(texture);
            let mesh = &clio.mesh_buffers[mesh_index];
            assert_eq!(mesh.positions.len(), mesh.uvs.len());
            assert!(
                mesh.colors.iter().any(|color| *color != [1.0, 1.0, 1.0]),
                "clio {} must keep sampled source vertex colours",
                clio.meshes[mesh_index].name
            );
        }
        assert_eq!(
            texture_indices[0], texture_indices[2],
            "Clio non-lens lights and BODY_mm_lights lens group share the lights atlas"
        );
        assert_ne!(
            texture_indices[0], texture_indices[1],
            "Clio car_windows and lights groups must reference distinct source textures"
        );
        let brake_material = &clio.materials[clio.meshes[brake_index].material as usize];
        assert_eq!(brake_material.name, "imported_lens_3");
        assert!(
            brake_material.base_color_texture.is_none(),
            "Clio high brake lamp must be untextured"
        );
        assert!(
            clio.mesh_buffers[brake_index]
                .colors
                .iter()
                .all(|color| *color == TAILLIGHT_LENS_LIGHT_COLOR),
            "Clio high brake lamp must carry the opaque red light vertex colour"
        );
    }

    #[test]
    fn source_steering_wheel_nodes_are_not_road_wheels() {
        assert!(is_steering_wheel_node("LOD_A_STEERING_WHEEL_mm_cab"));
        assert!(is_steering_wheel_node("steering_wheel"));
        assert!(!is_steering_wheel_node("FL_WHEEL"));
        assert!(!is_steering_wheel_node("LOD_A_WHEEL_mm_wheel"));
        assert!(!is_steering_wheel_node("STEERING_COLUMN"));
    }

    #[test]
    fn cabin_nodes_route_to_body_cabin_and_skip_steering() {
        assert!(is_cabin_node("LOD_A_INTERIOR_mm_cab"));
        assert!(is_cabin_node("LOD_A_DOOR_LEFT_mm_cab"));
        assert!(is_cabin_node("LOD_A_DOOR_RIGHT_mm_cab"));
        assert!(is_cabin_node("INTERIOR_trim"));
        assert!(!is_cabin_node("LOD_A_STEERING_WHEEL_mm_cab"));
        assert!(!is_cabin_node("LOD_A_BODY_mm_ext"));
        assert!(!is_cabin_node("LOD_A_GLASS_FRONT_mm_windows"));
        assert!(!is_cabin_node("glass_mirror"));
    }

    #[test]
    fn mirror_glass_stays_out_of_windscreen_glass_split() {
        assert!(!is_glass_split_node("LOD_A_MIRROR_GLASS_RIGHT_mm_misc"));
        assert!(!is_glass_split_node("LOD_A_MIRROR_GLASS_LEFT_mm_misc"));
        assert!(is_glass_split_node("LOD_A_GLASS_FRONT_mm_windows"));
        assert!(is_glass_split_node("LOD_A_GLASS_LEFT_mm_windows"));
        assert!(
            is_glass_split_node("glass_mirror"),
            "Skort's symmetric glass_mirror window copy must remain glass"
        );
    }

    #[test]
    fn fallback_eye_prefers_calibration_then_open_wheel_then_interior_then_default() {
        let calibration = CarCalibration {
            cockpit_camera: Some(sim_types::CameraShotCalibration {
                eye: [0.12, 1.02, 0.33],
                target: [0.12, 1.0, -20.0],
                fov_y: 1.0,
            }),
            bonnet_camera: None,
            dash: None,
            collision_box: None,
            steering_wheel: None,
        };
        assert_eq!(
            fallback_cockpit_eye(true, 700.0, Some(&calibration)),
            [0.12, 1.02, 0.33]
        );
        assert_eq!(
            fallback_cockpit_eye(true, 700.0, None),
            OPEN_WHEEL_COCKPIT_EYE
        );
        assert_eq!(
            fallback_cockpit_eye(false, 850.0, None),
            OPEN_WHEEL_COCKPIT_EYE
        );
        assert_eq!(
            fallback_cockpit_eye(true, 1270.0, None),
            INTERIOR_COCKPIT_EYE
        );
        assert_eq!(
            fallback_cockpit_eye(false, 1270.0, None),
            DEFAULT_COCKPIT_EYE
        );
    }

    #[test]
    fn default_placement_sits_in_front_of_cockpit_dials() {
        let rx7 = default_steering_wheel_transform(bounds(), false, 1270.0, None);
        assert!((rx7.translation[2] - (-0.17)).abs() < 1e-5);
        assert!(
            rx7.translation[2] > -0.22,
            "wheel should sit closer to the driver than the dial plane"
        );
        assert!(
            rx7.translation[2] < 0.25,
            "wheel should sit ahead of the eye"
        );

        let open_wheel = default_steering_wheel_transform(bounds(), false, 628.0, None);
        assert_eq!(open_wheel.translation, [0.0, 0.545, -0.18]);
        assert_eq!(open_wheel.scale, [0.9, 0.9, 0.9]);
        assert!(
            open_wheel.translation[2] > -0.32 && open_wheel.translation[2] < 0.16,
            "GP67 wheel should sit between the dash plane and driver eye"
        );
        let interior = default_steering_wheel_transform(bounds(), true, 700.0, None);
        assert_eq!(
            interior.translation, open_wheel.translation,
            "open-wheel mass override should win over source interior"
        );
        assert_eq!(interior.scale, open_wheel.scale);
        let interior = default_steering_wheel_transform(bounds(), true, 1270.0, None);
        assert_eq!(interior.translation, [-0.4, 0.88, -0.32]);
        assert_eq!(interior.scale, [1.0, 1.0, 1.0]);
        assert_eq!(rx7.scale, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn default_placement_clamps_to_car_bounds() {
        let tight = Aabb {
            min: [-0.2, 0.0, -0.2],
            max: [0.2, 0.5, 0.2],
        };
        let placement = default_steering_wheel_transform(tight, false, 1270.0, None);
        for axis in 0..3 {
            assert!(placement.translation[axis] >= tight.min[axis]);
            assert!(placement.translation[axis] <= tight.max[axis]);
        }
    }

    #[test]
    fn wheel_assembly_parts_are_tyres_and_rotors_not_wheels() {
        assert!(is_wheel_assembly_part("LOD_A_TYRE_mm_tyre.003"));
        assert!(is_wheel_assembly_part("LOD_A_ROTOR_mm_rotor.002"));
        assert!(!is_wheel_assembly_part("LOD_A_WHEEL_mm_wheel"));
        assert!(!is_wheel_assembly_part(
            "LOD_A_BRAKE_CALIPER_FRONT_LEFT_mm_misc"
        ));
        assert!(!is_wheel_assembly_part("LOD_A_STEERING_WHEEL_mm_cab"));
    }

    #[test]
    fn negative_determinant_flips_triangle_winding() {
        assert!(!winding_flip_for_matrix(Mat4::IDENTITY));
        assert!(!winding_flip_for_matrix(Mat4::from_scale(Vec3::new(
            1.0, 2.0, 3.0
        ))));
        assert!(winding_flip_for_matrix(Mat4::from_scale(Vec3::new(
            -1.0, 1.0, 1.0
        ))));
        assert!(winding_flip_for_matrix(Mat4::from_scale(Vec3::splat(-1.0))));

        let mut kept = Vec::new();
        push_triangle_indices(&mut kept, &[0, 1, 2, 3, 4, 5], 10, false);
        assert_eq!(kept, vec![10, 11, 12, 13, 14, 15]);

        let mut flipped = Vec::new();
        push_triangle_indices(&mut flipped, &[0, 1, 2, 3, 4, 5], 10, true);
        assert_eq!(flipped, vec![10, 12, 11, 13, 15, 14]);
    }

    #[test]
    fn body_mm_lights_geometry_routes_to_textured_lens_clusters() {
        for car in [
            "mercedes-190e-evo2",
            "shelby-gt500",
            "honda-s2000-gt",
            "renault-clio-cup",
            "lotus-3-eleven",
        ] {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../fixtures/cars/{car}/{car}.glb"));
            let (document, buffers, _images) =
                gltf::import(&path).expect("fixture GLB import for BODY lights check");
            let scene = document
                .default_scene()
                .or_else(|| document.scenes().next())
                .expect("fixture scene");
            let mut body_vertices = 0usize;
            let mut body_node_found = false;
            for node in scene_nodes(&scene) {
                let name = node.name().unwrap_or("").to_string();
                let Some(mesh) = node.mesh() else {
                    continue;
                };
                if !is_body_lights_node(&name) {
                    continue;
                }
                body_node_found = true;
                assert!(
                    is_lens_node(&name) && !is_lights_node(&name),
                    "{car} {name} must route to body_lens, not body_lights"
                );
                for primitive in mesh.primitives() {
                    let material = primitive.material();
                    assert!(
                        has_base_color_texture(&material),
                        "{car} {name} must carry its source lights texture"
                    );
                    body_vertices += primitive_vertex_count(&primitive, &buffers);
                }
            }
            assert!(body_node_found, "{car} must have a BODY_mm_lights node");
            assert!(body_vertices > 0, "{car} must have BODY_mm_lights geometry");

            let visual = import_car(&path).expect("fixture import").visual;
            let body_lens_groups: Vec<usize> = visual
                .meshes
                .iter()
                .enumerate()
                .filter(|(index, mesh)| {
                    (mesh.name == "body_lens" || mesh.name.starts_with("body_lens_"))
                        && visual.materials[mesh.material as usize]
                            .base_color_texture
                            .is_some()
                        && !visual.mesh_buffers[*index].positions.is_empty()
                })
                .map(|(index, _)| index)
                .collect();
            assert!(
                !body_lens_groups.is_empty(),
                "{car} must have a textured body_lens group for BODY_mm_lights"
            );
            let body_lens_vertices: usize = body_lens_groups
                .iter()
                .map(|&index| visual.mesh_buffers[index].positions.len())
                .sum();
            assert!(
                body_lens_vertices >= body_vertices,
                "{car} textured body_lens groups must include BODY_mm_lights geometry"
            );
        }

        let clio_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/cars/renault-clio-cup/renault-clio-cup.glb");
        let clio = import_car(&clio_path).expect("clio GLB import").visual;
        let body_lens_index = clio
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_lens_2")
            .expect("Clio BODY_mm_lights body_lens_2 mesh");
        let material = &clio.materials[clio.meshes[body_lens_index].material as usize];
        assert_eq!(material.name, "imported_lens_2");
        assert!(
            material.base_color_texture.is_some(),
            "Clio BODY_mm_lights mesh must be textured from the lights atlas"
        );
        let mesh = &clio.mesh_buffers[body_lens_index];
        let cluster_count = |side: f32| {
            mesh.indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|triangle| {
                    let center: [f32; 3] = std::array::from_fn(|axis| {
                        triangle
                            .iter()
                            .map(|&vertex| mesh.positions[vertex as usize][axis])
                            .sum::<f32>()
                            / 3.0
                    });
                    center[0] * side > 0.55
                        && center[0].abs() <= 0.80
                        && center[1] >= 0.83
                        && center[1] <= 1.0
                        && center[2] >= 1.5
                        && center[2] <= 1.9
                })
                .count()
        };
        let left = cluster_count(-1.0);
        let right = cluster_count(1.0);
        assert_eq!(left, 34, "Clio left cluster BODY_mm_lights triangles");
        assert_eq!(right, 34, "Clio right cluster BODY_mm_lights triangles");
        assert!(
            mesh.colors.iter().any(|color| {
                let max = color[0].max(color[1]).max(color[2]);
                let min = color[0].min(color[1]).min(color[2]);
                !(color[0] > 0.05 && color[0] > color[1] * 1.5 && color[0] > color[2] * 1.5)
                    && max - min < 0.15
                    && color[0] > 0.20
            }),
            "Clio BODY_mm_lights must include neutral-grey reverse-classifiable colours"
        );
        assert!(
            mesh.colors.iter().any(|color| {
                color[0] > 0.05 && color[0] > color[1] * 1.5 && color[0] > color[2] * 1.5
            }),
            "Clio BODY_mm_lights must include dark-red brake-classifiable colours"
        );
    }

    #[test]
    fn negative_scale_winding_agrees_with_transformed_normals() {
        let matrix = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(1.0, 0.0, 0.0);
        let c = Vec3::new(0.0, 1.0, 0.0);
        let normal = (b - a).cross(c - a);
        let normal_matrix = Mat3::from_mat4(matrix).inverse().transpose();
        let transformed_normal = (normal_matrix * normal).normalize();
        let wa = matrix.transform_point3(a);
        let wb = matrix.transform_point3(b);
        let wc = matrix.transform_point3(c);
        let source_winding = (wb - wa).cross(wc - wa).normalize();
        assert!(
            (source_winding + transformed_normal).length() < 1e-5,
            "reflection reverses winding relative to transformed normals"
        );
        let flipped_winding = (wc - wa).cross(wb - wa).normalize();
        assert!(
            (flipped_winding - transformed_normal).length() < 1e-5,
            "swapped triangle winding matches transformed normals"
        );
    }
}

#[cfg(test)]
mod texture_mapping_tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::Cursor;

    struct GlbBuilder {
        bin: Vec<u8>,
        views: Vec<Value>,
        accessors: Vec<Value>,
    }

    impl GlbBuilder {
        fn new() -> Self {
            Self {
                bin: Vec::new(),
                views: Vec::new(),
                accessors: Vec::new(),
            }
        }

        fn align(&mut self) {
            while !self.bin.len().is_multiple_of(4) {
                self.bin.push(0);
            }
        }

        fn add_view(&mut self, bytes: &[u8]) -> usize {
            self.align();
            let offset = self.bin.len();
            self.bin.extend_from_slice(bytes);
            self.views.push(json!({
                "buffer": 0,
                "byteOffset": offset,
                "byteLength": bytes.len(),
            }));
            self.views.len() - 1
        }

        fn add_image(&mut self, image: &image::RgbaImage) -> usize {
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(image.clone())
                .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
                .expect("encode png");
            self.add_view(&png)
        }

        fn add_positions(&mut self, positions: &[[f32; 3]]) -> usize {
            let mut bytes = Vec::with_capacity(positions.len() * 12);
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for position in positions {
                for (axis, value) in position.iter().enumerate() {
                    min[axis] = min[axis].min(*value);
                    max[axis] = max[axis].max(*value);
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
            }
            let view = self.add_view(&bytes);
            self.accessors.push(json!({
                "bufferView": view,
                "componentType": 5126,
                "count": positions.len(),
                "type": "VEC3",
                "min": min,
                "max": max,
            }));
            self.accessors.len() - 1
        }

        fn add_uvs(&mut self, uvs: &[[f32; 2]]) -> usize {
            let mut bytes = Vec::with_capacity(uvs.len() * 8);
            for uv in uvs {
                bytes.extend_from_slice(&uv[0].to_le_bytes());
                bytes.extend_from_slice(&uv[1].to_le_bytes());
            }
            let view = self.add_view(&bytes);
            self.accessors.push(json!({
                "bufferView": view,
                "componentType": 5126,
                "count": uvs.len(),
                "type": "VEC2",
            }));
            self.accessors.len() - 1
        }

        fn add_colors(&mut self, colors: &[[f32; 3]]) -> usize {
            let mut bytes = Vec::with_capacity(colors.len() * 16);
            for color in colors {
                bytes.extend_from_slice(&color[0].to_le_bytes());
                bytes.extend_from_slice(&color[1].to_le_bytes());
                bytes.extend_from_slice(&color[2].to_le_bytes());
                bytes.extend_from_slice(&1.0f32.to_le_bytes());
            }
            let view = self.add_view(&bytes);
            self.accessors.push(json!({
                "bufferView": view,
                "componentType": 5126,
                "count": colors.len(),
                "type": "VEC4",
            }));
            self.accessors.len() - 1
        }

        fn finish(self, mut document: Value) -> Vec<u8> {
            let object = document.as_object_mut().expect("glTF object");
            object.insert("bufferViews".into(), Value::Array(self.views));
            object.insert("accessors".into(), Value::Array(self.accessors));
            object.insert("buffers".into(), json!([{ "byteLength": self.bin.len() }]));
            let mut json_bytes = serde_json::to_vec(&document).expect("serialize glTF");
            while !json_bytes.len().is_multiple_of(4) {
                json_bytes.push(b' ');
            }
            let mut bin = self.bin;
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
            let mut glb = Vec::with_capacity(total);
            glb.extend_from_slice(b"glTF");
            glb.extend_from_slice(&2u32.to_le_bytes());
            glb.extend_from_slice(&(total as u32).to_le_bytes());
            glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
            glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
            glb.extend_from_slice(&json_bytes);
            glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
            glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
            glb.extend_from_slice(&bin);
            glb
        }
    }

    fn color_pixel(color: [u8; 3]) -> [u8; 4] {
        [color[0], color[1], color[2], 255]
    }

    fn sample_atlas_rgba(texture: &TextureRef, uv: [f32; 2]) -> [u8; 4] {
        let x =
            ((uv[0].clamp(0.0, 0.999_999) * texture.width as f32) as u32).min(texture.width - 1);
        let y =
            ((uv[1].clamp(0.0, 0.999_999) * texture.height as f32) as u32).min(texture.height - 1);
        let offset = ((y * texture.width + x) * 4) as usize;
        [
            texture.rgba8[offset],
            texture.rgba8[offset + 1],
            texture.rgba8[offset + 2],
            texture.rgba8[offset + 3],
        ]
    }

    fn sample_atlas(texture: &TextureRef, uv: [f32; 2]) -> [u8; 3] {
        let rgba = sample_atlas_rgba(texture, uv);
        [rgba[0], rgba[1], rgba[2]]
    }

    fn synthetic_texture_mapping_glb() -> Vec<u8> {
        let mut builder = GlbBuilder::new();
        let positions = builder.add_positions(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        let uv0 = builder.add_uvs(&[[0.9, 0.9], [0.9, 0.9], [0.9, 0.9]]);
        let uv1 = builder.add_uvs(&[[0.0, 0.0], [1.0, 1.0], [2.0, 1.0]]);
        let mut image = image::RgbaImage::from_pixel(4, 4, image::Rgba(color_pixel([0, 0, 0])));
        image.put_pixel(2, 1, image::Rgba(color_pixel([255, 0, 0])));
        image.put_pixel(0, 3, image::Rgba(color_pixel([0, 0, 255])));
        image.put_pixel(0, 1, image::Rgba(color_pixel([0, 255, 0])));
        let image_view = builder.add_image(&image);
        let document = json!({
            "asset": { "version": "2.0" },
            "extensionsUsed": ["KHR_texture_transform"],
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "name": "BODY", "mesh": 0 }],
            "meshes": [{
                "name": "body",
                "primitives": [{
                    "attributes": {
                        "POSITION": positions,
                        "TEXCOORD_0": uv0,
                        "TEXCOORD_1": uv1,
                    },
                    "material": 0,
                }],
            }],
            "materials": [{
                "name": "mapped_body",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {
                        "index": 0,
                        "texCoord": 0,
                        "extensions": {
                            "KHR_texture_transform": {
                                "offset": [0.6, 0.25],
                                "rotation": std::f32::consts::FRAC_PI_2,
                                "scale": [0.5, 0.5],
                                "texCoord": 1,
                            },
                        },
                    },
                },
            }],
            "textures": [{ "source": 0, "sampler": 0 }],
            "samplers": [{ "wrapS": 10497, "wrapT": 10497 }],
            "images": [{
                "bufferView": image_view,
                "mimeType": "image/png",
            }],
        });
        builder.finish(document)
    }

    #[test]
    fn base_colour_uv_mapping_honours_texcoord_transform_and_wrap() {
        let glb = synthetic_texture_mapping_glb();
        let (document, buffers, images) = gltf::import_slice(&glb).expect("synthetic GLB import");
        let scene = document
            .default_scene()
            .or_else(|| document.scenes().next())
            .expect("scene");
        let primitive = scene
            .nodes()
            .next()
            .and_then(|node| node.mesh())
            .and_then(|mesh| mesh.primitives().next())
            .expect("primitive");
        let mut mesh = empty_mesh();
        append_primitive(
            &mut mesh,
            &primitive,
            &buffers,
            &images,
            Mat4::IDENTITY,
            None,
            None,
        )
        .expect("append primitive");

        let close = |actual: f32, expected: f32| {
            assert!(
                (actual - expected).abs() < 1e-5,
                "expected {expected}, got {actual}"
            );
        };
        for (actual, expected) in mesh.uvs.iter().zip([[0.6, 0.25], [0.1, 0.75], [0.1, 1.25]]) {
            close(actual[0], expected[0]);
            close(actual[1], expected[1]);
        }
        let expected_colors = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
        for (actual, expected) in mesh.colors.iter().zip(expected_colors) {
            for axis in 0..3 {
                close(actual[axis], expected[axis]);
            }
        }
    }

    fn synthetic_wheel_atlas_glb() -> Vec<u8> {
        let mut builder = GlbBuilder::new();
        let body_positions =
            builder.add_positions(&[[-1.0, 0.0, -2.0], [1.0, 0.0, -2.0], [0.0, 1.0, 2.0]]);
        let wheel_positions =
            builder.add_positions(&[[-0.1, -0.1, 0.0], [0.1, -0.1, 0.0], [0.0, 0.1, 0.0]]);
        let rim_uvs = builder.add_uvs(&[[0.125, 0.5], [1.375, 0.5], [0.625, 0.5]]);
        let tyre_uvs = builder.add_uvs(&[[-0.25, 0.5], [0.375, 0.5], [0.625, 0.5]]);
        let misc_uvs = builder.add_uvs(&[[0.5, 0.5], [0.5, 0.5], [0.5, 0.5]]);

        // Opaque wheel materials ignore low source alpha; a genuinely cutout
        // (MASK) material keeps its source alpha.
        let mut rim = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 40]));
        let rim_colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
        for y in 0..4 {
            for (x, color) in rim_colors.iter().enumerate() {
                rim.put_pixel(x as u32, y, image::Rgba([color[0], color[1], color[2], 40]));
            }
        }
        let mut tyre = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 96]));
        let tyre_colors = [[255, 255, 0], [255, 0, 255], [0, 255, 255], [255, 255, 255]];
        for y in 0..4 {
            for (x, color) in tyre_colors.iter().enumerate() {
                tyre.put_pixel(x as u32, y, image::Rgba([color[0], color[1], color[2], 96]));
            }
        }
        let rim_view = builder.add_image(&rim);
        let tyre_view = builder.add_image(&tyre);

        let wheels = [
            ("WHEEL_FL", [-0.8, 0.3, -1.3]),
            ("WHEEL_FR", [0.8, 0.3, -1.3]),
            ("WHEEL_RL", [-0.8, 0.3, 1.3]),
            ("WHEEL_RR", [0.8, 0.3, 1.3]),
        ];
        let nodes: Vec<Value> = std::iter::once(json!({ "name": "BODY", "mesh": 0 }))
            .chain(wheels.iter().map(|(name, translation)| {
                json!({
                    "name": name,
                    "mesh": 1,
                    "translation": translation,
                })
            }))
            .collect();
        let document = json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
            "nodes": nodes,
            "meshes": [
                {
                    "name": "body",
                    "primitives": [{
                        "attributes": { "POSITION": body_positions },
                        "material": 0,
                    }],
                },
                {
                    "name": "wheel",
                    "primitives": [
                        {
                            "attributes": {
                                "POSITION": wheel_positions,
                                "TEXCOORD_0": rim_uvs,
                            },
                            "material": 1,
                        },
                        {
                            "attributes": {
                                "POSITION": wheel_positions,
                                "TEXCOORD_0": tyre_uvs,
                            },
                            "material": 2,
                        },
                        {
                            "attributes": {
                                "POSITION": wheel_positions,
                                "TEXCOORD_0": misc_uvs,
                            },
                            "material": 3,
                        },
                    ],
                },
            ],
            "materials": [
                {
                    "name": "body_mat",
                    "pbrMetallicRoughness": { "baseColorFactor": [1.0, 0.0, 0.0, 1.0] },
                },
                {
                    "name": "wheel_rim",
                    "pbrMetallicRoughness": {
                        "baseColorTexture": { "index": 0 },
                    },
                },
                {
                    "name": "wheel_tyre",
                    "alphaMode": "MASK",
                    "pbrMetallicRoughness": {
                        "baseColorTexture": { "index": 1 },
                    },
                },
                {
                    "name": "wheel_misc",
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.2, 0.4, 0.6, 1.0],
                    },
                },
            ],
            "textures": [
                { "source": 0, "sampler": 0 },
                { "source": 1, "sampler": 1 },
            ],
            "samplers": [
                { "wrapS": 10497, "wrapT": 10497 },
                { "wrapS": 33071, "wrapT": 33071 },
            ],
            "images": [
                { "bufferView": rim_view, "mimeType": "image/png" },
                { "bufferView": tyre_view, "mimeType": "image/png" },
            ],
        });
        builder.finish(document)
    }

    #[test]
    fn wheel_texture_atlas_preserves_distinct_images_and_wrap() {
        let glb = synthetic_wheel_atlas_glb();
        let dir = std::env::temp_dir().join(format!("lapster-wheel-atlas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("synthetic-wheel-atlas.glb");
        std::fs::write(&path, &glb).expect("write GLB");
        let imported = import_car_with_textures(&path, true).expect("import synthetic car");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        let visual = imported.visual;

        assert_eq!(
            visual.textures.len(),
            1,
            "all wheel source images must be combined into one atlas texture"
        );
        let wheel_mesh_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "wheel_FL")
            .expect("wheel_FL mesh");
        let wheel_mesh = &visual.meshes[wheel_mesh_index];
        let wheel_material = &visual.materials[wheel_mesh.material as usize];
        assert_eq!(wheel_material.name, "imported_wheel");
        assert_eq!(wheel_material.base_color_texture, Some(0));
        let wheel = &visual.mesh_buffers[wheel_mesh_index];
        assert_eq!(wheel.positions.len(), 9);
        assert_eq!(wheel.uvs.len(), 9);
        assert_eq!(wheel.colors.len(), 9);
        assert!(
            wheel
                .uvs
                .iter()
                .all(|uv| uv.iter().all(|value| *value >= 0.0 && *value <= 1.0)),
            "atlas-remapped wheel UVs must stay inside the atlas"
        );
        let atlas = &visual.textures[0];

        let rim_expected = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
        for (index, expected) in rim_expected.iter().enumerate() {
            assert_eq!(
                sample_atlas(atlas, wheel.uvs[index]),
                *expected,
                "rim vertex {index} must sample its source rim image with repeat"
            );
            assert_eq!(
                wheel.colors[index],
                [1.0, 1.0, 1.0],
                "textured wheel factor must stay white"
            );
        }
        let tyre_expected = [[255, 255, 0], [255, 0, 255], [0, 255, 255]];
        for (index, expected) in tyre_expected.iter().enumerate() {
            let vertex = 3 + index;
            assert_eq!(
                sample_atlas(atlas, wheel.uvs[vertex]),
                *expected,
                "tyre vertex {index} must sample its source tyre image with clamp"
            );
            assert_eq!(wheel.colors[vertex], [1.0, 1.0, 1.0]);
        }
        for index in 6..9 {
            assert_eq!(
                sample_atlas(atlas, wheel.uvs[index]),
                [255, 255, 255],
                "untextured wheel primitive must sample the white atlas patch"
            );
            for (actual, expected) in wheel.colors[index].iter().zip([0.2, 0.4, 0.6]) {
                assert!((actual - expected).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn wheel_texture_atlas_is_baked_without_body_textures() {
        let glb = synthetic_wheel_atlas_glb();
        let dir = std::env::temp_dir().join(format!(
            "lapster-wheel-atlas-no-textures-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("synthetic-wheel-atlas.glb");
        std::fs::write(&path, &glb).expect("write GLB");
        let imported = import_car_with_textures(&path, false).expect("import synthetic car");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        let visual = imported.visual;

        assert_eq!(visual.textures.len(), 1);
        let body_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body")
            .expect("body mesh");
        let body = &visual.mesh_buffers[body_index];
        let body_material = &visual.materials[visual.meshes[body_index].material as usize];
        assert_eq!(body_material.name, "imported_body");
        assert!(
            body_material.base_color_texture.is_none(),
            "no-texture body must stay vertex-coloured"
        );
        assert!(
            body.colors
                .iter()
                .any(|color| color[0] > 0.9 && color[1] < 0.1),
            "body must keep sampled source vertex colours"
        );
        assert_eq!(
            visual
                .meshes
                .iter()
                .filter(|mesh| mesh.name == "body")
                .count(),
            1,
            "no-texture body must remain one merged mesh"
        );

        let wheel_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "wheel_FL")
            .expect("wheel_FL mesh");
        let wheel = &visual.mesh_buffers[wheel_index];
        let wheel_material = &visual.materials[visual.meshes[wheel_index].material as usize];
        assert_eq!(wheel_material.name, "imported_wheel");
        assert_eq!(
            wheel_material.base_color_texture,
            Some(0),
            "no-texture bake must still attach the wheel atlas to imported_wheel"
        );
        let atlas = &visual.textures[0];
        let rim_expected = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
        for (index, expected) in rim_expected.iter().enumerate() {
            assert_eq!(
                sample_atlas(atlas, wheel.uvs[index]),
                *expected,
                "rim vertex {index} must sample its remapped wheel atlas tile"
            );
        }
        let tyre_expected = [[255, 255, 0], [255, 0, 255], [0, 255, 255]];
        for (index, expected) in tyre_expected.iter().enumerate() {
            assert_eq!(
                sample_atlas(atlas, wheel.uvs[3 + index]),
                *expected,
                "tyre vertex {index} must sample its remapped wheel atlas tile"
            );
        }
    }

    #[test]
    fn generic_lod_node_layout_uses_vertex_colours_and_shares_wheel_mesh() {
        let mut builder = GlbBuilder::new();
        let body_positions =
            builder.add_positions(&[[-0.8, 0.2, -1.9], [0.8, 0.2, -1.9], [0.0, 1.2, 1.9]]);
        let details_positions =
            builder.add_positions(&[[-0.4, 0.3, -1.0], [0.4, 0.3, -1.0], [0.0, 0.5, 1.0]]);
        let glass_positions =
            builder.add_positions(&[[-0.6, 0.8, -1.0], [0.6, 0.8, -1.0], [0.0, 1.2, 0.6]]);
        let wheel_positions =
            builder.add_positions(&[[-0.1, -0.1, -0.3], [0.1, -0.1, -0.3], [0.0, 0.1, 0.3]]);
        let white = builder.add_colors(&[[1.0, 1.0, 1.0]; 3]);
        let trim = builder.add_colors(&[[0.5, 0.25, 0.125]; 3]);
        let dark_glass = builder.add_colors(&[[0.02, 0.03, 0.04]; 3]);
        let wheel_color = builder.add_colors(&[[0.2, 0.21, 0.23]; 3]);
        let document = json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0, 1, 2, 3, 4, 5, 6] }],
            "nodes": [
                { "name": "BODY_PAINT", "mesh": 0 },
                { "name": "DETAILS", "mesh": 1 },
                { "name": "GLASS", "mesh": 2 },
                { "name": "WHEEL_FL", "mesh": 3, "translation": [0.7, 0.3, 1.15] },
                { "name": "WHEEL_FR", "mesh": 3, "translation": [-0.7, 0.3, 1.15] },
                { "name": "WHEEL_RL", "mesh": 3, "translation": [0.7, 0.3, -1.32] },
                { "name": "WHEEL_RR", "mesh": 3, "translation": [-0.7, 0.3, -1.32] },
            ],
            "meshes": [
                {
                    "name": "BODY_PAINT",
                    "primitives": [{
                        "attributes": { "POSITION": body_positions, "COLOR_0": white },
                        "material": 0,
                    }],
                },
                {
                    "name": "DETAILS",
                    "primitives": [{
                        "attributes": { "POSITION": details_positions, "COLOR_0": trim },
                        "material": 3,
                    }],
                },
                {
                    "name": "GLASS",
                    "primitives": [{
                        "attributes": { "POSITION": glass_positions, "COLOR_0": dark_glass },
                        "material": 2,
                    }],
                },
                {
                    "name": "WHEEL",
                    "primitives": [{
                        "attributes": { "POSITION": wheel_positions, "COLOR_0": wheel_color },
                        "material": 1,
                    }],
                },
            ],
            "materials": [
                {
                    "name": "paint",
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.42, 0.015, 0.015, 1.0],
                    },
                },
                {
                    "name": "wheel",
                    "pbrMetallicRoughness": { "baseColorFactor": [1.0, 1.0, 1.0, 1.0] },
                },
                {
                    "name": "glass",
                    "pbrMetallicRoughness": { "baseColorFactor": [1.0, 1.0, 1.0, 0.35] },
                    "alphaMode": "BLEND",
                    "doubleSided": true,
                },
                {
                    "name": "details",
                    "pbrMetallicRoughness": { "baseColorFactor": [1.0, 1.0, 1.0, 1.0] },
                },
            ],
        });
        let glb = builder.finish(document);
        let dir =
            std::env::temp_dir().join(format!("lapster-generic-layout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("generic-layout.glb");
        std::fs::write(&path, &glb).expect("write GLB");
        let imported = import_car(&path).expect("import generic car");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        let visual = imported.visual;

        let close = |actual: f32, expected: f32| {
            assert!(
                (actual - expected).abs() < 1e-4,
                "expected {expected}, got {actual}"
            );
        };
        let body_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body")
            .expect("body mesh");
        let body = &visual.mesh_buffers[body_index];
        assert_eq!(
            body.colors.len(),
            6,
            "paint and details merge into one body"
        );
        let has_color = |expected: [f32; 3]| {
            body.colors.iter().any(|color| {
                color
                    .iter()
                    .zip(expected)
                    .all(|(actual, expected)| (actual - expected).abs() < 1e-4)
            })
        };
        assert!(
            has_color([0.42, 0.015, 0.015]),
            "BODY_PAINT must keep the red paint factor"
        );
        assert!(
            has_color([0.5, 0.25, 0.125]),
            "DETAILS COLOR_0 vertex colours must survive the bake"
        );

        let glass_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "body_glass")
            .expect("body_glass mesh");
        assert_eq!(
            visual.materials[visual.meshes[glass_index].material as usize].name,
            "imported_glass"
        );
        for color in &visual.mesh_buffers[glass_index].colors {
            for (actual, expected) in color.iter().zip([0.035, 0.045, 0.055]) {
                close(*actual, expected);
            }
        }

        assert_eq!(visual.wheels.len(), 4);
        let wheel_indices: Vec<u32> = visual.wheels.iter().map(|wheel| wheel.mesh).collect();
        assert!(
            wheel_indices.iter().all(|index| *index == wheel_indices[0]),
            "four WHEEL_* nodes sharing one source mesh should share one baked wheel mesh"
        );
        let wheel_meshes = visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name.starts_with("wheel_"))
            .count();
        assert_eq!(wheel_meshes, 1, "shared source wheel emits one wheel mesh");
        let wheel = &visual.mesh_buffers[visual.wheels[0].mesh as usize];
        assert!(
            wheel
                .colors
                .iter()
                .all(|color| (color[0] - 0.2).abs() < 1e-4),
            "wheel COLOR_0 vertex colours must survive the bake"
        );
        assert!(
            imported.physics.wheels[0].is_front && imported.physics.wheels[0].position[2] < 0.0,
            "front wheels face -Z after the importer yaw flip"
        );
        assert!(
            !imported.physics.wheels[2].is_front && imported.physics.wheels[2].position[2] > 0.0,
            "rear wheels sit at +Z after the importer yaw flip"
        );
        assert!((imported.physics.wheelbase - 2.47).abs() < 0.01);
    }

    #[test]
    fn wheel_atlas_forces_opaque_source_alpha_and_preserves_mask_alpha() {
        let glb = synthetic_wheel_atlas_glb();
        let dir =
            std::env::temp_dir().join(format!("lapster-wheel-atlas-alpha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("synthetic-wheel-atlas.glb");
        std::fs::write(&path, &glb).expect("write GLB");
        let imported = import_car_with_textures(&path, false).expect("import synthetic car");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        let visual = imported.visual;
        let wheel_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "wheel_FL")
            .expect("wheel_FL mesh");
        let wheel = &visual.mesh_buffers[wheel_index];
        let atlas = &visual.textures[0];

        for uv in &wheel.uvs[0..3] {
            assert_eq!(
                sample_atlas_rgba(atlas, *uv)[3],
                255,
                "opaque wheel material must force source alpha to 255"
            );
        }
        for uv in &wheel.uvs[3..6] {
            assert_eq!(
                sample_atlas_rgba(atlas, *uv)[3],
                96,
                "masked/cutout wheel material must keep its source alpha"
            );
        }
    }
}
