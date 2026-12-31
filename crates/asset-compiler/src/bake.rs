use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use sim_asset::{archive, sha256, write_pack, ChunkSpec};
use sim_types::{
    Aabb, AssetKind, AssetManifest, AssetStats, CarCalibration, CarCategory, CarTuning, CarVisual,
    ChunkKind, DriveLayout, EntryPoints, MaterialRef, MeshBuffers, MeshRef, TextureRef,
    TrackCollision, TrackVisual, WheelVisual, ENGINE_FRAME, ENGINE_UNITS, MAGIC, SCHEMA_VERSION,
};
use std::fs;
use std::path::Path;

use crate::mesh::{bounds, build_box, build_cylinder, build_plane, merge_bounds};
use crate::source::{
    validate_source_header, CarSource, CollisionPrimitive, Primitive, TextureSource, TrackSource,
};

pub fn bake_car(dir: &Path) -> Result<Vec<u8>> {
    let source_path = dir.join("car.json");
    let source_bytes = fs::read(&source_path)
        .with_context(|| format!("failed to read {}", source_path.display()))?;
    let source: CarSource = serde_json::from_slice(&source_bytes)
        .with_context(|| format!("failed to parse {}", source_path.display()))?;
    validate_source_header(
        &source.schema,
        &source.kind,
        "car",
        &source.units,
        &source.frame,
    )?;

    if source.physics.wheels.len() != 4 {
        bail!("car physics must contain exactly four wheels");
    }
    if source.visual.wheels.len() != 4 {
        bail!("car visual must contain exactly four wheels");
    }
    if source.physics.mass <= 0.0 {
        bail!("car mass must be positive");
    }
    let category = source
        .category
        .context("car source is missing a required category (expected \"road\" or \"gp67\")")?;

    let (visual, visual_bounds, stats) = build_car_visual(&source.visual)?;
    let physics = source.physics;
    let physics_bytes = archive(&physics)?;
    let visual_bytes = archive(&visual)?;

    let chunks = vec![
        ChunkSpec {
            kind: ChunkKind::Physics,
            bytes: physics_bytes,
        },
        ChunkSpec {
            kind: ChunkKind::Visual,
            bytes: visual_bytes,
        },
    ];

    let manifest = AssetManifest {
        magic: MAGIC,
        schema_version: SCHEMA_VERSION,
        kind: AssetKind::Car,
        category: Some(category),
        differential: None,
        calibration: None,
        id: source.id,
        source_hash: sha256(&source_bytes),
        units: ENGINE_UNITS,
        frame: ENGINE_FRAME,
        bounds: visual_bounds,
        chunks: Vec::new(),
        entrypoints: EntryPoints {
            physics: Some(0),
            visual: Some(1),
            collision: None,
            metadata: None,
            audio: None,
            texture: None,
            race: None,
        },
        stats,
        warnings: Vec::new(),
    };

    Ok(write_pack(manifest, chunks)?)
}

pub fn bake_car_glb(path: &Path, category: CarCategory) -> Result<Vec<u8>> {
    bake_car_glb_with_textures(path, false, category)
}

pub fn bake_car_glb_with_textures(
    path: &Path,
    use_textures: bool,
    category: CarCategory,
) -> Result<Vec<u8>> {
    bake_car_glb_with_physics(path, use_textures, None, category)
}

pub fn bake_car_glb_with_physics(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
) -> Result<Vec<u8>> {
    bake_car_glb_with_options(path, use_textures, physics_xml, category, None, None)
}

/// Bake a GLB car, optionally overriding its physics with a `CarTuning` and
/// its manifest id.
///
/// The tuning is sanitized before it is applied, after any Speed Dreams physics
/// XML. When a tuning override is supplied its serialized setup JSON is folded
/// into `source_hash`, so a tuned pack baked from the same GLB is distinguishable
/// from the stock pack.
pub fn bake_car_glb_with_options(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    tuning: Option<&CarTuning>,
    manifest_id: Option<&str>,
) -> Result<Vec<u8>> {
    bake_car_glb_with_livery(
        path,
        use_textures,
        physics_xml,
        category,
        tuning,
        manifest_id,
        None,
    )
}

/// Bake a GLB car with an optional baked livery overlay.
///
/// A livery adds a transparent decal mesh and generated texture without
/// touching the body paint, lights or trim. The livery name is folded into
/// `source_hash` so a liveried pack is distinguishable from the same car
/// baked without one.
#[allow(clippy::too_many_arguments)]
pub fn bake_car_glb_with_livery(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    tuning: Option<&CarTuning>,
    manifest_id: Option<&str>,
    livery: Option<&str>,
) -> Result<Vec<u8>> {
    bake_car_glb_with_livery_and_scale(
        path,
        use_textures,
        physics_xml,
        category,
        tuning,
        manifest_id,
        livery,
        1.0,
    )
}

/// Bake a GLB car with an optional livery overlay and uniform import scale.
///
/// The scale applies to the imported visual geometry, wheel positions/radii,
/// bounds, and the GLB-derived physics dimensions. The scale is folded into
/// `source_hash` when it differs from 1.0.
#[allow(clippy::too_many_arguments)]
pub fn bake_car_glb_with_livery_and_scale(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    tuning: Option<&CarTuning>,
    manifest_id: Option<&str>,
    livery: Option<&str>,
    scale: f32,
) -> Result<Vec<u8>> {
    bake_car_glb_with_livery_scale_and_calibration(
        path,
        use_textures,
        physics_xml,
        category,
        tuning,
        manifest_id,
        livery,
        scale,
        None,
    )
}

/// Bake a GLB car with optional per-car visual calibration.
///
/// When a calibration is supplied its parsed value is stored on the manifest
/// and its exact JSON bytes are folded into `source_hash`, so packs with
/// different calibration are distinguishable.
#[allow(clippy::too_many_arguments)]
pub fn bake_car_glb_with_calibration(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    tuning: Option<&CarTuning>,
    manifest_id: Option<&str>,
    livery: Option<&str>,
    scale: f32,
    calibration: Option<(&CarCalibration, &[u8])>,
) -> Result<Vec<u8>> {
    bake_car_glb_with_livery_scale_and_calibration(
        path,
        use_textures,
        physics_xml,
        category,
        tuning,
        manifest_id,
        livery,
        scale,
        calibration,
    )
}

/// Bake a GLB car with an explicit drivetrain layout.
///
/// `Front` drives the front wheels (FWD), `Rear` drives the rear wheels, and
/// `All` drives all four wheels. The selected layout is applied to
/// `CarPhysics.drivetrain.drive_layout` and each wheel's `driven` flag.
pub fn bake_car_glb_with_drive_layout(
    path: &Path,
    use_textures: bool,
    category: CarCategory,
    drive_layout: DriveLayout,
) -> Result<Vec<u8>> {
    bake_car_glb_with_livery_scale_calibration_and_layout(
        path,
        use_textures,
        None,
        category,
        None,
        None,
        None,
        1.0,
        None,
        drive_layout,
    )
}

/// Deepest GLB car bake entry point, combining every optional override.
#[allow(clippy::too_many_arguments)]
pub fn bake_car_glb_with_livery_scale_and_calibration(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    tuning: Option<&CarTuning>,
    manifest_id: Option<&str>,
    livery: Option<&str>,
    scale: f32,
    calibration: Option<(&CarCalibration, &[u8])>,
) -> Result<Vec<u8>> {
    bake_car_glb_with_livery_scale_calibration_and_layout(
        path,
        use_textures,
        physics_xml,
        category,
        tuning,
        manifest_id,
        livery,
        scale,
        calibration,
        DriveLayout::Rear,
    )
}

/// Deepest GLB car bake entry point, also applying the drivetrain layout.
#[allow(clippy::too_many_arguments)]
pub fn bake_car_glb_with_livery_scale_calibration_and_layout(
    path: &Path,
    use_textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    tuning: Option<&CarTuning>,
    manifest_id: Option<&str>,
    livery: Option<&str>,
    scale: f32,
    calibration: Option<(&CarCalibration, &[u8])>,
    drive_layout: DriveLayout,
) -> Result<Vec<u8>> {
    if !scale.is_finite() || scale <= 0.0 {
        bail!("car scale must be a positive finite number, got {scale}");
    }
    if let Some((calibration, _)) = calibration {
        if !calibration.is_valid() {
            bail!(
                "invalid car calibration: values must be finite, fov_y and collision_box half extents must be positive"
            );
        }
    }
    let source_bytes =
        fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut imported = crate::glb::import_car_with_textures_scaled(path, use_textures, scale)?;
    if let Some(physics_xml) = physics_xml {
        crate::speed_dreams::apply_physics(&mut imported.physics, physics_xml)?;
    }
    let sanitized = tuning.map(|tuning| {
        let mut tuning = tuning.clone();
        tuning.sanitize();
        tuning
    });
    if let Some(tuning) = &sanitized {
        tuning.apply_to(&mut imported.physics);
    }
    apply_drive_layout(&mut imported.physics, drive_layout);
    if let Some(livery) = livery {
        crate::livery::apply_livery(&mut imported.visual, livery)?;
    }
    crate::glb::attach_shared_steering_wheel(
        &mut imported.visual,
        imported.bounds,
        imported.physics.mass,
        calibration.map(|(calibration, _)| calibration),
    )?;
    let statistics = stats(
        &imported.visual.meshes,
        &imported.visual.materials,
        &imported.visual.textures,
        &imported.visual.mesh_buffers,
    );
    let physics_bytes = archive(&imported.physics)?;
    let visual_bytes = archive(&imported.visual)?;
    let chunks = vec![
        ChunkSpec {
            kind: ChunkKind::Physics,
            bytes: physics_bytes,
        },
        ChunkSpec {
            kind: ChunkKind::Visual,
            bytes: visual_bytes,
        },
    ];
    let id = manifest_id
        .map(str::to_string)
        .or_else(|| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "imported-car".to_string());
    let source_hash = if sanitized.is_some()
        || livery.is_some()
        || scale != 1.0
        || calibration.is_some()
        || drive_layout != DriveLayout::Rear
    {
        let mut hasher = Sha256::new();
        hasher.update(&source_bytes);
        if let Some(tuning) = &sanitized {
            let setup_bytes = serde_json::to_vec(tuning)
                .context("failed to serialize car tuning for source hash")?;
            hasher.update([0]);
            hasher.update(setup_bytes);
        }
        if let Some(livery) = livery {
            hasher.update([0]);
            hasher.update(b"livery");
            hasher.update([0]);
            hasher.update(livery.as_bytes());
        }
        if scale != 1.0 {
            hasher.update([0]);
            hasher.update(b"scale");
            hasher.update([0]);
            hasher.update(scale.to_bits().to_le_bytes());
        }
        if let Some((_, calibration_bytes)) = calibration {
            hasher.update([0]);
            hasher.update(b"calibration");
            hasher.update([0]);
            hasher.update(calibration_bytes);
        }
        if drive_layout != DriveLayout::Rear {
            hasher.update([0]);
            hasher.update(b"drive-layout");
            hasher.update([0]);
            hasher.update([match drive_layout {
                DriveLayout::Front => 1u8,
                DriveLayout::Rear => 2u8,
                DriveLayout::All => 3u8,
            }]);
        }
        let digest = hasher.finalize();
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&digest);
        hash
    } else {
        sha256(&source_bytes)
    };
    let manifest = AssetManifest {
        magic: MAGIC,
        schema_version: SCHEMA_VERSION,
        kind: AssetKind::Car,
        category: Some(category),
        differential: sanitized
            .as_ref()
            .map(|tuning| tuning.drivetrain.differential),
        calibration: calibration.map(|(calibration, _)| calibration.clone()),
        id,
        source_hash,
        units: ENGINE_UNITS,
        frame: ENGINE_FRAME,
        bounds: imported.bounds,
        chunks: Vec::new(),
        entrypoints: EntryPoints {
            physics: Some(0),
            visual: Some(1),
            collision: None,
            metadata: None,
            audio: None,
            texture: None,
            race: None,
        },
        stats: statistics,
        warnings: imported.warnings,
    };

    Ok(write_pack(manifest, chunks)?)
}

/// Set the drivetrain layout and keep every wheel's `driven` flag consistent.
fn apply_drive_layout(physics: &mut sim_types::CarPhysics, drive_layout: DriveLayout) {
    physics.drivetrain.drive_layout = drive_layout;
    for wheel in &mut physics.wheels {
        wheel.driven = match drive_layout {
            DriveLayout::Front => wheel.is_front,
            DriveLayout::Rear => !wheel.is_front,
            DriveLayout::All => true,
        };
    }
}

/// Rewrite only the manifest category, preserving every chunk verbatim.
///
/// The existing chunks are read back in manifest order and written through
/// `write_pack`, which recomputes the same hashes and offsets. Nothing in the
/// geometry or physics payload changes.
pub fn set_category(bytes: &[u8], category: CarCategory) -> Result<Vec<u8>> {
    let pack = sim_asset::Pack::from_bytes(bytes)?;
    let mut manifest = pack.manifest().clone();
    manifest.category = Some(category);
    let chunks = manifest
        .chunks
        .iter()
        .map(|chunk| {
            Ok(ChunkSpec {
                kind: chunk.kind,
                bytes: pack.chunk_bytes(chunk.kind)?.to_vec(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(write_pack(manifest, chunks)?)
}

pub fn bake_ac_track(dir: &Path) -> Result<Vec<u8>> {
    bake_ac_track_scaled(dir, 1.0)
}

pub fn bake_ac_track_scaled(dir: &Path, scale: f32) -> Result<Vec<u8>> {
    bake_ac_track_with_overrides(dir, scale, None)
}

pub fn bake_ac_track_with_overrides(
    dir: &Path,
    scale: f32,
    overrides: Option<&Path>,
) -> Result<Vec<u8>> {
    let imported = crate::ac_track::import_track_scaled_with_overrides(dir, scale, overrides)?;
    let statistics = stats(
        &imported.visual.meshes,
        &imported.visual.materials,
        &imported.visual.textures,
        &imported.visual.mesh_buffers,
    );
    let visual_bytes = archive(&imported.visual)?;
    let collision_bytes = archive(&imported.collision)?;
    let metadata_bytes = archive(&imported.metadata)?;
    let chunks = vec![
        ChunkSpec {
            kind: ChunkKind::Visual,
            bytes: visual_bytes,
        },
        ChunkSpec {
            kind: ChunkKind::Collision,
            bytes: collision_bytes,
        },
        ChunkSpec {
            kind: ChunkKind::Metadata,
            bytes: metadata_bytes,
        },
    ];
    let id = dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ac-track")
        .to_string();
    let manifest = AssetManifest {
        magic: MAGIC,
        schema_version: SCHEMA_VERSION,
        kind: AssetKind::Track,
        category: None,
        differential: None,
        calibration: None,
        id,
        source_hash: tree_hash(dir)?,
        units: ENGINE_UNITS,
        frame: ENGINE_FRAME,
        bounds: imported.bounds,
        chunks: Vec::new(),
        entrypoints: EntryPoints {
            physics: None,
            visual: Some(0),
            collision: Some(1),
            metadata: Some(2),
            audio: None,
            texture: None,
            race: None,
        },
        stats: statistics,
        warnings: imported.warnings,
    };

    Ok(write_pack(manifest, chunks)?)
}

pub fn bake_glb_track(dir: &Path) -> Result<Vec<u8>> {
    track_pack::bake_glb_track_dir(dir)
}

pub fn bake_track(dir: &Path) -> Result<Vec<u8>> {
    let source_path = dir.join("track.json");
    let source_bytes = fs::read(&source_path)
        .with_context(|| format!("failed to read {}", source_path.display()))?;
    let source: TrackSource = serde_json::from_slice(&source_bytes)
        .with_context(|| format!("failed to parse {}", source_path.display()))?;
    validate_source_header(
        &source.schema,
        &source.kind,
        "track",
        &source.units,
        &source.frame,
    )?;

    if source.metadata.spawns.is_empty() {
        bail!("track metadata must contain at least one spawn point");
    }
    track_pack::validate_start_grid(&source.metadata.start_grid)?;

    let (visual, visual_bounds, stats) = build_track_visual(&source.visual)?;
    let (collision, collision_bounds) = build_track_collision(&source.collision.primitives)?;
    let metadata = source.metadata;

    let visual_bytes = archive(&visual)?;
    let collision_bytes = archive(&collision)?;
    let metadata_bytes = archive(&metadata)?;

    let chunks = vec![
        ChunkSpec {
            kind: ChunkKind::Visual,
            bytes: visual_bytes,
        },
        ChunkSpec {
            kind: ChunkKind::Collision,
            bytes: collision_bytes,
        },
        ChunkSpec {
            kind: ChunkKind::Metadata,
            bytes: metadata_bytes,
        },
    ];

    let manifest = AssetManifest {
        magic: MAGIC,
        schema_version: SCHEMA_VERSION,
        kind: AssetKind::Track,
        category: None,
        differential: None,
        calibration: None,
        id: source.id,
        source_hash: sha256(&source_bytes),
        units: ENGINE_UNITS,
        frame: ENGINE_FRAME,
        bounds: merge_bounds(Some(visual_bounds), &collision_bounds),
        chunks: Vec::new(),
        entrypoints: EntryPoints {
            physics: None,
            visual: Some(0),
            collision: Some(1),
            metadata: Some(2),
            audio: None,
            texture: None,
            race: None,
        },
        stats,
        warnings: Vec::new(),
    };

    Ok(write_pack(manifest, chunks)?)
}

fn build_textures(source: &[TextureSource]) -> Result<Vec<TextureRef>> {
    let mut textures = Vec::with_capacity(source.len());
    for texture in source {
        if texture.width == 0 || texture.height == 0 {
            bail!("texture {} has zero dimensions", texture.name);
        }
        if texture.width > 2048 || texture.height > 2048 {
            bail!("texture {} exceeds the 2048px budget", texture.name);
        }
        let rgba8 = generate_texture(&texture.generator, texture.width, texture.height)?;
        textures.push(TextureRef {
            name: texture.name.clone(),
            mime: texture.mime.clone(),
            hash: sha256(&rgba8),
            width: texture.width,
            height: texture.height,
            rgba8,
        });
    }
    Ok(textures)
}

fn validate_materials(materials: &[MaterialRef], texture_count: usize) -> Result<()> {
    for material in materials {
        if let Some(index) = material.base_color_texture {
            if index as usize >= texture_count {
                bail!(
                    "material {} references missing texture {}",
                    material.name,
                    index
                );
            }
        }
    }
    Ok(())
}

fn generate_texture(generator: &str, width: u32, height: u32) -> Result<Vec<u8>> {
    match generator {
        "gauge" => Ok(generate_gauge(width, height)),
        "checker" => Ok(generate_checker(width, height)),
        other => bail!("unsupported texture generator {other}"),
    }
}

fn generate_checker(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let cell = (width.min(height) / 8).max(1);
    for y in 0..height {
        for x in 0..width {
            let bright = ((x / cell) + (y / cell)) & 1 == 0;
            let color = if bright {
                [220, 230, 255, 255]
            } else {
                [35, 72, 120, 255]
            };
            set_pixel(&mut pixels, width, x, y, color);
        }
    }
    pixels
}

fn generate_gauge(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let w = width as f32;
    let h = height as f32;
    let cx = w * 0.5;
    let cy = h * 0.52;
    let radius = w.min(h) * 0.37;
    let border = (w.min(h) * 0.045).max(2.0);
    for y in 0..height {
        for x in 0..width {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let edge = fx < border || fy < border || fx > w - border || fy > h - border;
            let distance = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let mut color = if edge {
                [214, 229, 255, 255]
            } else {
                [17, 29, 46, 255]
            };
            if distance <= radius + 1.5 && distance >= radius - 1.5 {
                color = [120, 190, 255, 255];
            }
            if distance < radius - 5.0 {
                color = [9, 16, 27, 255];
            }
            set_pixel(&mut pixels, width, x, y, color);
        }
    }
    for tick in 0..9 {
        let angle = -2.356 + tick as f32 * 0.589;
        let inner = radius * 0.72;
        let outer = radius * 0.92;
        draw_line(
            &mut pixels,
            width,
            (cx + angle.cos() * inner, cy + angle.sin() * inner),
            (cx + angle.cos() * outer, cy + angle.sin() * outer),
            [210, 232, 255, 255],
            2,
        );
    }
    draw_line(
        &mut pixels,
        width,
        (cx, cy),
        (
            cx + 0.62f32.cos() * radius * 0.66,
            cy + 0.62f32.sin() * radius * 0.66,
        ),
        [255, 102, 72, 255],
        3,
    );
    draw_circle(
        &mut pixels,
        width,
        height,
        cx,
        cy,
        3.0,
        [255, 190, 120, 255],
    );
    pixels
}

fn set_pixel(pixels: &mut [u8], width: u32, x: u32, y: u32, color: [u8; 4]) {
    if x >= width {
        return;
    }
    let height = pixels.len() as u32 / (width * 4);
    if y >= height {
        return;
    }
    let index = ((y * width + x) * 4) as usize;
    pixels[index..index + 4].copy_from_slice(&color);
}

fn draw_line(
    pixels: &mut [u8],
    width: u32,
    from: (f32, f32),
    to: (f32, f32),
    color: [u8; 4],
    thickness: u32,
) {
    let (x0, y0) = from;
    let (x1, y1) = to;
    let steps = ((x1 - x0).abs().max((y1 - y0).abs())).ceil() as u32 + 1;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        for oy in 0..thickness {
            for ox in 0..thickness {
                set_pixel(
                    pixels,
                    width,
                    (x.round() as i32 + ox as i32 - 1).max(0) as u32,
                    (y.round() as i32 + oy as i32 - 1).max(0) as u32,
                    color,
                );
            }
        }
    }
}

fn draw_circle(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 4],
) {
    let min_x = (cx - radius).floor().max(0.0) as u32;
    let max_x = (cx + radius).ceil().min(width as f32 - 1.0) as u32;
    let min_y = (cy - radius).floor().max(0.0) as u32;
    let max_y = (cy + radius).ceil().min(height as f32 - 1.0) as u32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let distance = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            if distance <= radius {
                set_pixel(pixels, width, x, y, color);
            }
        }
    }
}

fn build_car_visual(
    source: &crate::source::CarVisualSource,
) -> Result<(CarVisual, Aabb, AssetStats)> {
    let material_indices = material_indices(&source.materials);
    let textures = build_textures(&source.textures)?;
    validate_materials(&source.materials, textures.len())?;
    let mut meshes = Vec::with_capacity(source.primitives.len());
    let mut mesh_buffers = Vec::with_capacity(source.primitives.len());
    let mut total = None;

    for primitive in &source.primitives {
        let mesh = build_primitive(primitive, &material_indices)?;
        let mesh_bounds = bounds(&mesh);
        total = Some(merge_bounds(total, &mesh_bounds));
        meshes.push(mesh_ref(
            primitive.id(),
            &mesh,
            material_indices[primitive.material()],
        ));
        mesh_buffers.push(mesh);
    }

    let wheels: [WheelVisual; 4] = source
        .wheels
        .clone()
        .try_into()
        .map_err(|_| anyhow::anyhow!("car visual must contain exactly four wheels"))?;
    for wheel in &wheels {
        if wheel.mesh as usize >= meshes.len() {
            bail!(
                "wheel {} references missing mesh {}",
                wheel.name,
                wheel.mesh
            );
        }
    }

    let visual = CarVisual {
        meshes,
        materials: source.materials.clone(),
        textures,
        mesh_buffers,
        body: source.body,
        wheels,
        steering_wheel: source.steering_wheel,
    };
    let stats = stats(
        &visual.meshes,
        &visual.materials,
        &visual.textures,
        &visual.mesh_buffers,
    );
    Ok((visual, total.unwrap_or(empty_bounds()), stats))
}

fn build_track_visual(
    source: &crate::source::TrackVisualSource,
) -> Result<(TrackVisual, Aabb, AssetStats)> {
    let material_indices = material_indices(&source.materials);
    let textures = build_textures(&source.textures)?;
    validate_materials(&source.materials, textures.len())?;
    let mut meshes = Vec::with_capacity(source.primitives.len());
    let mut mesh_buffers = Vec::with_capacity(source.primitives.len());
    let mut total = None;

    for primitive in &source.primitives {
        let mesh = build_primitive(primitive, &material_indices)?;
        let mesh_bounds = bounds(&mesh);
        total = Some(merge_bounds(total, &mesh_bounds));
        meshes.push(mesh_ref(
            primitive.id(),
            &mesh,
            material_indices[primitive.material()],
        ));
        mesh_buffers.push(mesh);
    }

    let visual = TrackVisual {
        meshes,
        materials: source.materials.clone(),
        textures,
        mesh_buffers,
        instances: Vec::new(),
    };
    let stats = stats(
        &visual.meshes,
        &visual.materials,
        &visual.textures,
        &visual.mesh_buffers,
    );
    Ok((visual, total.unwrap_or(empty_bounds()), stats))
}

fn build_track_collision(primitives: &[CollisionPrimitive]) -> Result<(TrackCollision, Aabb)> {
    let mut collision = TrackCollision {
        vertices: Vec::new(),
        indices: Vec::new(),
        surface_ids: Vec::new(),
        bounds: empty_bounds(),
    };
    let mut total = None;

    for primitive in primitives {
        let mesh = match primitive {
            CollisionPrimitive::Plane { size, position, .. } => build_plane(*size, *position),
            CollisionPrimitive::BoxShape { size, position, .. } => build_box(*size, *position),
        };
        let base = collision.vertices.len() as u32;
        collision.vertices.extend_from_slice(&mesh.positions);
        collision
            .indices
            .extend(mesh.indices.iter().map(|index| index + base));
        for _ in 0..mesh.indices.len() / 3 {
            collision.surface_ids.push(primitive.surface());
        }
        let mesh_bounds = bounds(&mesh);
        total = Some(merge_bounds(total, &mesh_bounds));
    }

    collision.bounds = total.unwrap_or(empty_bounds());
    let bounds = collision.bounds;
    Ok((collision, bounds))
}

fn build_primitive(
    primitive: &Primitive,
    material_indices: &std::collections::HashMap<&str, usize>,
) -> Result<MeshBuffers> {
    if !material_indices.contains_key(primitive.material()) {
        bail!(
            "primitive {} references unknown material {}",
            primitive.id(),
            primitive.material()
        );
    }
    match primitive {
        Primitive::BoxShape { size, position, .. } => Ok(build_box(*size, *position)),
        Primitive::Plane { size, position, .. } => Ok(build_plane(*size, *position)),
        Primitive::Cylinder {
            radius,
            width,
            axis,
            segments,
            position,
            ..
        } => build_cylinder(*radius, *width, axis, *segments, *position),
    }
}

fn material_indices(materials: &[MaterialRef]) -> std::collections::HashMap<&str, usize> {
    materials
        .iter()
        .enumerate()
        .map(|(index, material)| (material.name.as_str(), index))
        .collect()
}

fn mesh_ref(name: &str, mesh: &MeshBuffers, material: usize) -> MeshRef {
    MeshRef {
        name: name.to_string(),
        vertex_offset: 0,
        vertex_count: mesh.positions.len() as u32,
        index_offset: 0,
        index_count: mesh.indices.len() as u32,
        material: material as u16,
        bounds: bounds(mesh),
        lod: 0,
    }
}

fn stats(
    meshes: &[MeshRef],
    materials: &[MaterialRef],
    textures: &[TextureRef],
    buffers: &[MeshBuffers],
) -> AssetStats {
    AssetStats {
        vertices: buffers.iter().map(|mesh| mesh.positions.len() as u32).sum(),
        triangles: buffers
            .iter()
            .map(|mesh| mesh.indices.len() as u32 / 3)
            .sum(),
        materials: materials.len() as u16,
        textures: textures.len() as u16,
        draw_calls: meshes.len() as u16,
    }
}

fn empty_bounds() -> Aabb {
    Aabb {
        min: [0.0; 3],
        max: [0.0; 3],
    }
}

fn tree_hash(dir: &Path) -> Result<[u8; 32]> {
    let mut files = Vec::new();
    collect_source_files(dir, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for path in files {
        let relative = path.strip_prefix(dir).unwrap_or(&path);
        let relative = relative.to_string_lossy();
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(fs::read(&path)?);
        hasher.update([0]);
    }
    let digest = hasher.finalize();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&digest);
    Ok(hash)
}

fn collect_source_files(dir: &Path, files: &mut Vec<std::path::PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_source_files(&path, files)?;
        } else if path.extension().and_then(|value| value.to_str()) != Some("sima") {
            files.push(path);
        }
    }
    Ok(())
}

pub fn inspect(bytes: &[u8]) -> Result<()> {
    let pack = sim_asset::Pack::from_bytes(bytes)?;
    let manifest = pack.manifest();
    println!("asset: {} ({:?})", manifest.id, manifest.kind);
    println!("category: {:?}", manifest.category);
    println!(
        "schema: {}  chunks: {}  bounds: {:?}..{:?}",
        manifest.schema_version,
        manifest.chunks.len(),
        manifest.bounds.min,
        manifest.bounds.max
    );
    println!(
        "stats: {} verts, {} tris, {} materials, {} textures, {} draw calls",
        manifest.stats.vertices,
        manifest.stats.triangles,
        manifest.stats.materials,
        manifest.stats.textures,
        manifest.stats.draw_calls
    );

    for (index, chunk) in manifest.chunks.iter().enumerate() {
        println!(
            "  [{index}] {:<10} off={:<8} len={:<8} align={} hash={}",
            chunk.kind.as_str(),
            chunk.offset,
            chunk.len,
            chunk.align,
            hex_prefix(&chunk.hash)
        );
    }

    match manifest.kind {
        AssetKind::Car => {
            let physics = pack.car_physics_owned()?;
            println!(
                "car: mass={} kg wheelbase={} m drive={:?}",
                physics.mass, physics.wheelbase, physics.drivetrain.drive_layout
            );
            println!(
                "engine: idle={} rpm redline={} rpm gears={}",
                physics.engine.idle_rpm,
                physics.engine.redline_rpm,
                physics.drivetrain.gear_ratios.len()
            );
            for wheel in &physics.wheels {
                println!(
                    "  wheel {:<2} pos={:?} r={} front={} driven={}",
                    wheel.name, wheel.position, wheel.radius, wheel.is_front, wheel.driven
                );
            }
            let visual = pack.car_visual_owned()?;
            println!(
                "visual: {} meshes, {} material(s), {} wheel node(s)",
                visual.meshes.len(),
                visual.materials.len(),
                visual.wheels.len()
            );
        }
        AssetKind::Track => {
            let metadata = pack.track_metadata_owned()?;
            let collision = pack.track_collision_owned()?;
            let visual = pack.track_visual_owned()?;
            println!(
                "track: {} length={} m spawns={} surfaces={} sectors={}",
                metadata.name,
                metadata.length,
                metadata.spawns.len(),
                metadata.surfaces.len(),
                metadata.sectors.len()
            );
            println!(
                "collision: {} vertices, {} triangles",
                collision.vertices.len(),
                collision.indices.len() / 3
            );
            println!(
                "visual: {} meshes, {} material(s), {} mesh buffer(s)",
                visual.meshes.len(),
                visual.materials.len(),
                visual.mesh_buffers.len()
            );
        }
    }

    Ok(())
}

pub fn validate(bytes: &[u8]) -> Result<()> {
    let pack = sim_asset::Pack::from_bytes(bytes)?;
    println!(
        "ok: {} ({:?}), {} chunks, {} bytes",
        pack.manifest().id,
        pack.manifest().kind,
        pack.manifest().chunks.len(),
        bytes.len()
    );
    Ok(())
}

fn hex_prefix(hash: &[u8; 32]) -> String {
    hash.iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
