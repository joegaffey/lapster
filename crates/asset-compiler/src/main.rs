use anyhow::{bail, Context, Result};
use asset_compiler::bake;
use sim_types::{CarCalibration, CarCategory, CarTuning, DriveLayout};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command, kind, dir] if command == "bake" => {
            bake_asset(kind, Path::new(dir), None)?;
        }
        [command, kind, dir, out] if command == "bake" => {
            bake_asset(kind, Path::new(dir), Some(Path::new(out)))?;
        }
        [command, rest @ ..] if command == "bake-glb" => {
            let args = parse_glb_args(rest)?;
            bake_glb(
                &args.input,
                args.out.as_deref(),
                args.textures,
                args.physics_xml.as_deref(),
                args.category,
                args.id.as_deref(),
                args.setup.as_deref(),
                args.livery.as_deref(),
                args.scale,
                args.calibration.as_deref(),
                args.drive_layout,
            )?;
        }
        [command, dir] if command == "bake-glb-track" => {
            bake_glb_track(Path::new(dir), None)?;
        }
        [command, dir, out] if command == "bake-glb-track" => {
            bake_glb_track(Path::new(dir), Some(Path::new(out)))?;
        }
        [command, dir] if command == "bake-ac-track" => {
            bake_ac_track(Path::new(dir), None, 1.0, None)?;
        }
        [command, dir, flag, value] if command == "bake-ac-track" && *flag == "--scale" => {
            bake_ac_track(Path::new(dir), None, parse_scale(value)?, None)?;
        }
        [command, dir, flag, value]
            if command == "bake-ac-track" && *flag == "--texture-overrides" =>
        {
            bake_ac_track(Path::new(dir), None, 1.0, Some(Path::new(value)))?;
        }
        [command, dir, out] if command == "bake-ac-track" => {
            bake_ac_track(Path::new(dir), Some(Path::new(out)), 1.0, None)?;
        }
        [command, dir, out, flag, value] if command == "bake-ac-track" && *flag == "--scale" => {
            bake_ac_track(
                Path::new(dir),
                Some(Path::new(out)),
                parse_scale(value)?,
                None,
            )?;
        }
        [command, dir, out, flag, value]
            if command == "bake-ac-track" && *flag == "--texture-overrides" =>
        {
            bake_ac_track(
                Path::new(dir),
                Some(Path::new(out)),
                1.0,
                Some(Path::new(value)),
            )?;
        }
        [command, pack] if command == "inspect" => {
            let bytes = read_pack(pack)?;
            bake::inspect(&bytes)?;
        }
        [command, pack] if command == "validate" => {
            let bytes = read_pack(pack)?;
            bake::validate(&bytes)?;
        }
        [command, pack, category] if command == "set-category" => {
            set_category(pack, category, None)?;
        }
        [command, pack, category, out] if command == "set-category" => {
            set_category(pack, category, Some(Path::new(out)))?;
        }
        _ => {
            usage();
            bail!("invalid arguments");
        }
    }
    Ok(())
}

fn parse_scale(value: &str) -> Result<f32> {
    let scale: f32 = value
        .parse()
        .with_context(|| format!("invalid track scale {value}"))?;
    if !scale.is_finite() || scale <= 0.0 {
        bail!("track scale must be a positive finite number, got {scale}");
    }
    Ok(scale)
}

fn parse_car_scale(value: &str) -> Result<f32> {
    let scale: f32 = value
        .parse()
        .with_context(|| format!("invalid car scale {value}"))?;
    if !scale.is_finite() || scale <= 0.0 {
        bail!("car scale must be a positive finite number, got {scale}");
    }
    Ok(scale)
}

fn bake_glb_track(dir: &Path, out: Option<&Path>) -> Result<()> {
    let bytes = bake::bake_glb_track(dir)?;
    let output = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.join("pack.sima"));
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(&output, &bytes).with_context(|| format!("failed to write {}", output.display()))?;
    println!(
        "baked GLB track {} -> {} ({} bytes)",
        dir.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

fn bake_ac_track(
    dir: &Path,
    out: Option<&Path>,
    scale: f32,
    overrides: Option<&Path>,
) -> Result<()> {
    let bytes = bake::bake_ac_track_with_overrides(dir, scale, overrides)?;
    let output = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.join("pack.sima"));
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(&output, &bytes).with_context(|| format!("failed to write {}", output.display()))?;
    println!(
        "baked AC track {} -> {} at scale {scale} ({} bytes)",
        dir.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

fn bake_asset(kind: &str, dir: &Path, out: Option<&Path>) -> Result<()> {
    let bytes = match kind {
        "car" => bake::bake_car(dir)?,
        "track" => bake::bake_track(dir)?,
        other => bail!("unknown asset kind {other}; expected car or track"),
    };
    let output = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.join("pack.sima"));
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(&output, &bytes).with_context(|| format!("failed to write {}", output.display()))?;
    println!(
        "baked {} -> {} ({} bytes)",
        dir.display(),
        output.display(),
        bytes.len()
    );
    Ok(())
}

fn parse_category(value: &str) -> Result<CarCategory> {
    match value {
        "road" => Ok(CarCategory::Road),
        "gp67" => Ok(CarCategory::Gp67),
        "drift" => Ok(CarCategory::Drift),
        other => bail!("invalid category {other}; expected road, gp67, or drift"),
    }
}

fn parse_drive_layout(value: &str) -> Result<DriveLayout> {
    match value {
        "front" => Ok(DriveLayout::Front),
        "rear" => Ok(DriveLayout::Rear),
        "all" => Ok(DriveLayout::All),
        other => bail!("invalid drive layout {other}; expected front, rear, or all"),
    }
}

fn parse_setup(path: &Path) -> Result<CarTuning> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .with_context(|| format!("failed to parse setup JSON {}", path.display()))?;
    let tuning_value = match value.get("setup") {
        Some(setup) => {
            let schema = value
                .get("schema")
                .and_then(|schema| schema.as_str())
                .unwrap_or("");
            if schema != "lapster/setup@1" {
                bail!(
                    "unsupported setup schema {schema:?} in {}; expected lapster/setup@1",
                    path.display()
                );
            }
            setup.clone()
        }
        None => value,
    };
    serde_json::from_value(tuning_value)
        .with_context(|| format!("failed to parse car tuning from {}", path.display()))
}

fn parse_calibration(path: &Path) -> Result<(CarCalibration, Vec<u8>)> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let calibration: CarCalibration = serde_json::from_slice(&bytes)
        .with_context(|| format!("failed to parse calibration JSON {}", path.display()))?;
    if !calibration.is_valid() {
        bail!(
            "invalid calibration in {}: values must be finite, fov_y must be positive, and collision_box half_width/half_length must be positive",
            path.display()
        );
    }
    Ok((calibration, bytes))
}

fn set_category(pack: &str, category: &str, out: Option<&Path>) -> Result<()> {
    let category = parse_category(category)?;
    let input = Path::new(pack);
    let bytes = fs::read(input).with_context(|| format!("failed to read {}", input.display()))?;
    let rewritten = bake::set_category(&bytes, category)?;
    let output = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| input.to_path_buf());
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
    }
    fs::write(&output, &rewritten)
        .with_context(|| format!("failed to write {}", output.display()))?;
    println!(
        "set category {category:?} on {} -> {} ({} bytes)",
        input.display(),
        output.display(),
        rewritten.len()
    );
    Ok(())
}

struct GlbArgs {
    input: PathBuf,
    out: Option<PathBuf>,
    textures: bool,
    physics_xml: Option<PathBuf>,
    category: CarCategory,
    id: Option<String>,
    setup: Option<PathBuf>,
    livery: Option<String>,
    scale: f32,
    calibration: Option<PathBuf>,
    drive_layout: DriveLayout,
}

fn parse_glb_args(args: &[String]) -> Result<GlbArgs> {
    let mut input = None;
    let mut out = None;
    let mut textures = false;
    let mut physics_xml = None;
    let mut category = None;
    let mut id = None;
    let mut setup = None;
    let mut livery = None;
    let mut scale = 1.0;
    let mut calibration = None;
    let mut drive_layout = DriveLayout::Rear;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--textures" => textures = true,
            "--physics-xml" => {
                index += 1;
                let value = args.get(index).context("--physics-xml requires a path")?;
                physics_xml = Some(PathBuf::from(value));
            }
            "--category" => {
                index += 1;
                let value = args.get(index).context("--category requires a value")?;
                category = Some(parse_category(value)?);
            }
            "--id" => {
                index += 1;
                let value = args.get(index).context("--id requires a value")?;
                id = Some(value.clone());
            }
            "--setup" => {
                index += 1;
                let value = args.get(index).context("--setup requires a path")?;
                setup = Some(PathBuf::from(value));
            }
            "--livery" => {
                index += 1;
                let value = args.get(index).context("--livery requires a value")?;
                livery = Some(parse_livery(value)?);
            }
            "--scale" => {
                index += 1;
                let value = args.get(index).context("--scale requires a value")?;
                scale = parse_car_scale(value)?;
            }
            "--calibration" => {
                index += 1;
                let value = args.get(index).context("--calibration requires a path")?;
                calibration = Some(PathBuf::from(value));
            }
            "--drive-layout" => {
                index += 1;
                let value = args.get(index).context("--drive-layout requires a value")?;
                drive_layout = parse_drive_layout(value)?;
            }
            flag if flag.starts_with("--") => bail!("unknown bake-glb option {flag}"),
            value if input.is_none() => input = Some(PathBuf::from(value)),
            value if out.is_none() => out = Some(PathBuf::from(value)),
            value => bail!("unexpected bake-glb argument {value}"),
        }
        index += 1;
    }
    Ok(GlbArgs {
        input: input.context("bake-glb requires a GLB path")?,
        out,
        textures,
        physics_xml,
        category: category.context("bake-glb requires --category <road|gp67|drift>")?,
        id,
        setup,
        livery,
        scale,
        calibration,
        drive_layout,
    })
}

fn parse_livery(value: &str) -> Result<String> {
    match value {
        "drift" => Ok(value.to_string()),
        other => bail!("invalid livery {other}; expected drift"),
    }
}

#[allow(clippy::too_many_arguments)]
fn bake_glb(
    input: &Path,
    out: Option<&Path>,
    textures: bool,
    physics_xml: Option<&Path>,
    category: CarCategory,
    id: Option<&str>,
    setup: Option<&Path>,
    livery: Option<&str>,
    scale: f32,
    calibration_path: Option<&Path>,
    drive_layout: DriveLayout,
) -> Result<()> {
    let tuning = setup.map(parse_setup).transpose()?;
    let calibration = calibration_path.map(parse_calibration).transpose()?;
    let bytes = bake::bake_car_glb_with_livery_scale_calibration_and_layout(
        input,
        textures,
        physics_xml,
        category,
        tuning.as_ref(),
        id,
        livery,
        scale,
        calibration
            .as_ref()
            .map(|(calibration, bytes)| (calibration, bytes.as_slice())),
        drive_layout,
    )?;
    let output = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| input.with_extension("sima"));
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(&output, &bytes).with_context(|| format!("failed to write {}", output.display()))?;
    let scale_note = if (scale - 1.0).abs() > f32::EPSILON {
        format!(" at scale {scale}")
    } else {
        String::new()
    };
    println!(
        "baked GLB {} -> {}{scale_note} ({} bytes){}",
        input.display(),
        output.display(),
        bytes.len(),
        if textures { " with textures" } else { "" }
    );
    Ok(())
}

fn read_pack(path: &str) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("failed to read {path}"))
}

fn usage() {
    eprintln!(
        "usage:\n  asset-compiler bake <car|track> <dir> [out]\n  asset-compiler bake-glb <car.glb> [out] --category <road|gp67|drift> [--id <manifest-id>] [--setup <file>] [--livery <drift>] [--scale <factor>] [--calibration <file>] [--drive-layout <front|rear|all>] [--textures] [--physics-xml <file>]\n  asset-compiler bake-glb-track <dir> [out]\n  asset-compiler bake-ac-track <dir> [out] [--scale <factor>] [--texture-overrides <file>]\n  asset-compiler set-category <pack> <road|gp67|drift> [out]\n  asset-compiler inspect <pack>\n  asset-compiler validate <pack>"
    );
}
