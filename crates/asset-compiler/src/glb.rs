use std::path::Path;

use anyhow::{bail, Context, Result};
use glam::{Mat3, Mat4, Quat, Vec3};
use gltf::image::Format;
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

struct WheelImport {
    source_name: String,
    mesh: MeshBuffers,
    center: Vec3,
}

struct WheelPart {
    source_name: String,
    mesh: MeshBuffers,
    center: Vec3,
}

struct BodyGroup {
    key: (u32, u32),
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

/// Decide per primitive whether it belongs to the semi-transparent
/// `body_glass` mesh. Mirror glass stays opaque body geometry, and a
/// `GLASS_*` node using exterior paint material stays in the body.
fn is_glass_split_primitive(node_name: &str, material_name: Option<&str>) -> bool {
    let upper = node_name.to_ascii_uppercase();
    if upper.contains("MIRROR_GLASS") {
        return false;
    }
    let glass_node = upper.contains("GLASS");
    if glass_node && !is_exterior_paint_material_name(material_name) {
        return true;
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
    let mut wheels = Vec::new();
    let mut wheel_parts = Vec::new();
    let mut warnings = Vec::new();
    let mut removed_logos = 0;
    let mut wheel_texture_image = None;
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
                let mut wheel_mesh = empty_mesh();
                for primitive in mesh.primitives() {
                    let texture_image = primitive_texture_image(&primitive);
                    if use_textures && wheel_texture_image.is_none() {
                        wheel_texture_image = texture_image;
                    }
                    append_primitive(
                        &mut wheel_mesh,
                        &primitive,
                        &buffers,
                        &images,
                        car,
                        Some(center),
                        if use_textures && texture_image.is_some() {
                            Some([1.0, 1.0, 1.0])
                        } else {
                            None
                        },
                    )?;
                }
                wheels.push(WheelImport {
                    source_name: name,
                    mesh: wheel_mesh,
                    center,
                });
            } else if is_wheel_assembly_part(&name) {
                // Models such as the Shelby GT500 export the rim, tyre, and
                // brake rotor as separate corner nodes sharing one transform.
                // Merge tyre/rotor geometry into the matching wheel below so
                // the wheel radius and rotation include them; calipers remain
                // static body geometry.
                let center = wheel_center(car, &mesh, &buffers)?;
                let mut part_mesh = empty_mesh();
                for primitive in mesh.primitives() {
                    let texture_image = primitive_texture_image(&primitive);
                    if use_textures && wheel_texture_image.is_none() {
                        wheel_texture_image = texture_image;
                    }
                    append_primitive(
                        &mut part_mesh,
                        &primitive,
                        &buffers,
                        &images,
                        car,
                        Some(center),
                        if use_textures && texture_image.is_some() {
                            Some([1.0, 1.0, 1.0])
                        } else {
                            None
                        },
                    )?;
                }
                wheel_parts.push(WheelPart {
                    source_name: name,
                    mesh: part_mesh,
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
                    if is_glass_split_primitive(&name, material.name()) {
                        let glass_color = standard_glass_vertex_color(&material);
                        append_primitive(
                            &mut glass,
                            &primitive,
                            &buffers,
                            &images,
                            car,
                            None,
                            glass_color,
                        )?;
                    } else {
                        let texture_image = primitive_texture_image(&primitive);
                        let texture_size = texture_image
                            .and_then(|index| images.get(index))
                            .map(|image| (image.width, image.height));
                        let key = texture_size.unwrap_or((0, 0));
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
                        if body_groups[group_index].image.is_none() {
                            body_groups[group_index].image = texture_image;
                        }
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
            append_mesh(&mut wheels[index].mesh, &part.mesh);
        } else {
            warnings.push(format!(
                "unmatched wheel assembly part {} kept as body geometry",
                part.source_name
            ));
            let mut translated = part.mesh;
            for position in &mut translated.positions {
                for (axis, offset) in position.iter_mut().zip(part.center.to_array()) {
                    *axis += offset;
                }
            }
            let key = (u32::MAX, body_groups.len() as u32);
            body_groups.push(BodyGroup {
                key,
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
            key: (0, 0),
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
    let wheel_material = materials.len() as u16;
    let glass_material = wheel_material + 1;
    let dashboard_material = glass_material + 1;
    let mut wheel_visuals = Vec::with_capacity(4);
    let mut world_bounds = Some(body_bounds);

    for wheel in wheels {
        let wheel_bounds = bounds(&wheel.mesh);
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
        let mesh_index = meshes.len();
        meshes.push(mesh_ref(
            &format!("wheel_{label}"),
            &wheel.mesh,
            wheel_material,
        ));
        mesh_buffers.push(wheel.mesh.clone());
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
    let wheel_texture = if use_textures {
        wheel_texture_image
            .map(|index| import_texture(&images[index], 512, "wheel", &mut textures))
            .transpose()?
    } else {
        None
    };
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
    if use_textures {
        if body_texture_found {
            warnings.push("imported body base-colour texture".to_string());
        }
        if wheel_texture.is_some() {
            warnings.push("imported wheel base-colour texture".to_string());
        }
    } else {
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

fn import_texture(
    source: &gltf::image::Data,
    max_dim: u32,
    name: &str,
    textures: &mut Vec<TextureRef>,
) -> Result<u32> {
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
    let mut image = image::RgbaImage::from_raw(source.width, source.height, rgba)
        .with_context(|| format!("failed to create image for {name}"))?;
    let longest = source.width.max(source.height);
    if longest > max_dim {
        let scale = max_dim as f32 / longest as f32;
        let width = ((source.width as f32 * scale).round() as u32).max(1);
        let height = ((source.height as f32 * scale).round() as u32).max(1);
        image = image::imageops::resize(&image, width, height, FilterType::Lanczos3);
    }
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
    Ok(index)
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
    let uvs = reader
        .read_tex_coords(0)
        .map(|uvs| uvs.into_f32().collect::<Vec<_>>())
        .unwrap_or_default();
    let normal_matrix = Mat3::from_mat4(matrix).inverse().transpose();
    let base = output.positions.len() as u32;
    let offset = center.unwrap_or(Vec3::ZERO);
    let flip_winding = winding_flip_for_matrix(matrix);

    for (index, position) in positions.iter().enumerate() {
        let world = matrix.transform_point3(Vec3::from_array(*position)) - offset;
        let normal = normal_matrix * Vec3::from_array(normals[index]);
        let uv = uvs.get(index).copied().unwrap_or([0.0, 0.0]);
        output.positions.push(world.to_array());
        output.normals.push(normal.normalize_or_zero().to_array());
        output.uvs.push(uv);
        output.colors.push(
            vertex_color.unwrap_or_else(|| material_color(&primitive.material(), images, uv)),
        );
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

fn material_color(
    material: &gltf::Material<'_>,
    images: &[gltf::image::Data],
    uv: [f32; 2],
) -> [f32; 3] {
    let pbr = material.pbr_metallic_roughness();
    let factor = pbr.base_color_factor();
    let mut color = [factor[0], factor[1], factor[2]];
    if material.name() == Some("Body_paint") {
        color = BODY_PAINT;
    }
    if let Some(info) = pbr.base_color_texture() {
        if let Some(image) = images.get(info.texture().source().index()) {
            let sample = sample_image(image, uv);
            color[0] *= sample[0];
            color[1] *= sample[1];
            color[2] *= sample[2];
        }
    }
    color
}

fn sample_image(image: &gltf::image::Data, uv: [f32; 2]) -> [f32; 3] {
    if image.width == 0 || image.height == 0 {
        return [1.0; 3];
    }
    let x = ((uv[0].clamp(0.0, 0.999_999) * image.width as f32) as u32).min(image.width - 1);
    let y = ((uv[1].clamp(0.0, 0.999_999) * image.height as f32) as u32).min(image.height - 1);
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
