use asset_compiler::bake::{
    bake_car, bake_car_glb, bake_car_glb_with_livery, bake_car_glb_with_livery_and_scale,
    bake_car_glb_with_options, bake_glb_track, bake_track, set_category,
};
use glam::{Quat, Vec3};
use sim_asset::{sha256, Pack, PackError};
use sim_types::{
    AssetKind, CarCalibration, CarCategory, CarTuning, ChunkKind, DriveLayout, PACK_FORMAT_VERSION,
    PACK_HEADER_SIZE, RACE_DATA_VERSION,
};
use std::path::PathBuf;

fn fixture_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

#[test]
fn car_bake_is_deterministic_and_round_trips() {
    let dir = fixture_dir("fixtures/cars/minimal");
    let first = bake_car(&dir).expect("car bake failed");
    let second = bake_car(&dir).expect("second car bake failed");
    assert_eq!(first, second);

    let pack = Pack::from_bytes(&first).expect("car pack failed validation");
    assert_eq!(pack.kind(), AssetKind::Car);
    assert_eq!(pack.manifest().category, Some(CarCategory::Road));

    let physics = pack.car_physics_owned().expect("physics load failed");
    assert_eq!(physics.mass, 1200.0);
    assert_eq!(physics.wheelbase, 2.6);
    assert_eq!(physics.wheels[0].name, "FL");
    assert_eq!(physics.wheels[0].position, [-0.9, 0.34, -1.3]);
    assert!(physics.wheels[0].is_front);
    assert!(physics.wheels[2].driven);
    assert_eq!(physics.engine.torque_curve.len(), 5);
    assert_eq!(physics.drivetrain.gear_ratios.len(), 6);

    let visual = pack.car_visual_owned().expect("visual load failed");
    assert_eq!(visual.meshes.len(), 3);
    assert_eq!(visual.mesh_buffers.len(), 3);
    assert_eq!(visual.wheels.len(), 4);
    assert_eq!(visual.materials.len(), 3);
    assert!(!visual.mesh_buffers[0].indices.is_empty());
    assert!(!visual.mesh_buffers[1].indices.is_empty());
}

#[test]
fn glb_car_bake_emits_category() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let bytes = bake_car_glb(&input, CarCategory::Gp67).expect("GLB car bake failed");
    let pack = Pack::from_bytes(&bytes).expect("GLB car pack failed validation");
    assert_eq!(pack.manifest().category, Some(CarCategory::Gp67));
}

#[test]
fn glb_car_bake_without_textures_merges_body_groups() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("GLB car bake failed");
    let pack = Pack::from_bytes(&bytes).expect("GLB car pack failed validation");
    let visual = pack.car_visual_owned().expect("GLB car visual");

    assert!(
        !visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "body_interior"),
        "a no-texture bake must not emit a separate body_interior mesh"
    );
    assert!(
        !visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "body_dashboard"),
        "a no-texture bake without DASHBOARD nodes must not emit body_dashboard"
    );
    assert!(
        !visual
            .materials
            .iter()
            .any(|material| material.name == "imported_dashboard"),
        "a bake without DASHBOARD nodes must not emit imported_dashboard"
    );
    assert_eq!(
        visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name == "body")
            .count(),
        1,
        "a no-texture bake must emit exactly one merged body mesh"
    );
    assert!(
        !visual
            .meshes
            .iter()
            .any(|mesh| mesh.name.starts_with("body_") && mesh.name != "body_glass"),
        "a no-texture bake must not emit per-group body_N meshes"
    );
    let body = visual
        .meshes
        .iter()
        .find(|mesh| mesh.name == "body")
        .expect("merged body mesh");
    let material = &visual.materials[body.material as usize];
    assert_eq!(material.name, "imported_body");
    assert!(material.base_color_texture.is_none());
}

#[test]
fn glb_car_bake_with_scale_scales_geometry_and_physics() {
    let input = fixture_dir("fixtures/cars/skort/skort.glb");
    let stock = bake_car_glb(&input, CarCategory::Road).expect("stock skort GLB bake failed");
    let scaled = bake_car_glb_with_livery_and_scale(
        &input,
        false,
        None,
        CarCategory::Road,
        None,
        Some("skort"),
        None,
        4.2,
    )
    .expect("scaled skort GLB bake failed");

    let stock_pack = Pack::from_bytes(&stock).expect("stock pack failed validation");
    let scaled_pack = Pack::from_bytes(&scaled).expect("scaled pack failed validation");
    assert_ne!(
        stock_pack.manifest().source_hash,
        scaled_pack.manifest().source_hash,
        "scaled source hash should differ from stock"
    );

    let stock_physics = stock_pack.car_physics_owned().expect("stock physics");
    let scaled_physics = scaled_pack.car_physics_owned().expect("scaled physics");
    let scale = 4.2;
    let close = |actual: f32, expected: f32| {
        assert!(
            (actual - expected).abs() <= expected.abs().max(1.0) * 1e-5,
            "expected {expected}, got {actual}"
        );
    };
    close(scaled_physics.wheelbase, stock_physics.wheelbase * scale);
    close(
        scaled_physics.track_width[0],
        stock_physics.track_width[0] * scale,
    );
    close(
        scaled_physics.track_width[1],
        stock_physics.track_width[1] * scale,
    );
    for (stock_wheel, scaled_wheel) in stock_physics.wheels.iter().zip(&scaled_physics.wheels) {
        for axis in 0..3 {
            close(
                scaled_wheel.position[axis],
                stock_wheel.position[axis] * scale,
            );
        }
        close(scaled_wheel.radius, stock_wheel.radius * scale);
        close(scaled_wheel.width, stock_wheel.width * scale);
        close(
            scaled_wheel.suspension.ride_height,
            stock_wheel.suspension.ride_height * scale,
        );
    }

    let stock_bounds = stock_pack.manifest().bounds;
    let scaled_bounds = scaled_pack.manifest().bounds;
    for axis in 0..3 {
        close(scaled_bounds.min[axis], stock_bounds.min[axis] * scale);
        close(scaled_bounds.max[axis], stock_bounds.max[axis] * scale);
    }

    let stock_visual = stock_pack.car_visual_owned().expect("stock visual");
    let scaled_visual = scaled_pack.car_visual_owned().expect("scaled visual");
    for (stock_wheel, scaled_wheel) in stock_visual.wheels.iter().zip(&scaled_visual.wheels) {
        for axis in 0..3 {
            close(
                scaled_wheel.transform.translation[axis],
                stock_wheel.transform.translation[axis] * scale,
            );
        }
        close(scaled_wheel.radius, stock_wheel.radius * scale);
        close(scaled_wheel.width, stock_wheel.width * scale);
    }
    for ((stock_mesh, stock_buffers), (scaled_mesh, scaled_buffers)) in stock_visual
        .meshes
        .iter()
        .zip(&stock_visual.mesh_buffers)
        .zip(scaled_visual.meshes.iter().zip(&scaled_visual.mesh_buffers))
    {
        assert_eq!(stock_mesh.name, scaled_mesh.name);
        assert_eq!(
            stock_buffers.positions.len(),
            scaled_buffers.positions.len()
        );
        if stock_mesh.name == "steering_wheel" {
            // The shared wheel GLB is already real scale and must not inherit
            // the car model's import scale.
            for (stock_pos, scaled_pos) in stock_buffers
                .positions
                .iter()
                .zip(&scaled_buffers.positions)
            {
                for axis in 0..3 {
                    assert!(
                        (scaled_pos[axis] - stock_pos[axis]).abs() < 1e-6,
                        "shared steering wheel geometry should stay real scale"
                    );
                }
            }
        } else {
            for (stock_pos, scaled_pos) in stock_buffers
                .positions
                .iter()
                .zip(&scaled_buffers.positions)
            {
                for axis in 0..3 {
                    close(scaled_pos[axis], stock_pos[axis] * scale);
                }
            }
        }
    }
}

#[test]
fn glb_import_splits_glass_by_node_name() {
    let input = fixture_dir("fixtures/cars/skort/skort.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("skort GLB bake failed");
    let pack = Pack::from_bytes(&bytes).expect("skort pack failed validation");
    let visual = pack.car_visual_owned().expect("skort visual");
    let glass_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_glass")
        .expect("workbench glass nodes should produce a body_glass mesh");
    let glass = &visual.meshes[glass_index];
    assert_eq!(
        visual.materials[glass.material as usize].name,
        "imported_glass"
    );
    assert!(
        !visual.mesh_buffers[glass_index].indices.is_empty(),
        "body_glass mesh should contain triangles"
    );
}

#[test]
fn skort_body_dashboard_is_split_with_dark_vertex_colors() {
    let input = fixture_dir("fixtures/cars/skort/skort.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("skort GLB bake failed");
    let pack = Pack::from_bytes(&bytes).expect("skort pack failed validation");
    let visual = pack.car_visual_owned().expect("skort visual");

    assert_eq!(
        visual.meshes.first().map(|mesh| mesh.name.as_str()),
        Some("body"),
        "body must remain mesh index 0"
    );
    let dashboard_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_dashboard")
        .expect("workbench DASHBOARD nodes should produce a body_dashboard mesh");
    let dashboard = &visual.mesh_buffers[dashboard_index];
    let dashboard_mesh = &visual.meshes[dashboard_index];
    let triangle_count = dashboard.indices.len() / 3;
    assert_eq!(
        triangle_count, 3_762,
        "body_dashboard should contain both source dashboard parts"
    );
    assert_eq!(
        dashboard.positions.len(),
        11_286,
        "body_dashboard should preserve the source dashboard vertices"
    );
    assert_eq!(dashboard_mesh.index_count, dashboard.indices.len() as u32);
    assert_eq!(
        dashboard_mesh.vertex_count,
        dashboard.positions.len() as u32
    );

    let material = &visual.materials[dashboard_mesh.material as usize];
    assert_eq!(material.name, "imported_dashboard");
    assert_eq!(material.base_color, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(material.metallic, 0.0);
    assert_eq!(material.roughness, 0.8);
    assert!(material.base_color_texture.is_none());
    assert!(!material.outline);

    assert!(
        !dashboard.colors.is_empty(),
        "body_dashboard should be vertex-coloured"
    );
    assert!(
        dashboard
            .colors
            .iter()
            .all(|color| color.iter().all(|channel| *channel == 0.0)),
        "body_dashboard vertex colours should be black to match the source dashboard material"
    );

    let fixture_bytes =
        std::fs::read(fixture_dir("fixtures/cars/skort/skort.sima")).expect("skort fixture pack");
    let fixture_pack =
        Pack::from_bytes(&fixture_bytes).expect("skort fixture pack failed validation");
    let fixture_visual = fixture_pack
        .car_visual_owned()
        .expect("skort fixture visual");
    let fixture_dashboard_index = fixture_visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_dashboard")
        .expect("checked-in skort pack should include body_dashboard");
    let fixture_dashboard = &fixture_visual.mesh_buffers[fixture_dashboard_index];
    assert_eq!(fixture_dashboard.indices.len() / 3, 3_762);
    assert!(
        fixture_dashboard
            .colors
            .iter()
            .all(|color| color.iter().all(|channel| *channel == 0.0)),
        "checked-in skort body_dashboard vertex colours should be black"
    );
    let fixture_material =
        &fixture_visual.materials[fixture_visual.meshes[fixture_dashboard_index].material as usize];
    assert_eq!(fixture_material.name, "imported_dashboard");
    assert!(!fixture_material.outline);
}

#[test]
fn skort_fixture_body_is_paintable_and_wheels_are_dark() {
    let path = fixture_dir("fixtures/cars/skort/skort.sima");
    let bytes = std::fs::read(&path).expect("skort fixture pack");
    let pack = Pack::from_bytes(&bytes).expect("skort fixture pack failed validation");
    let visual = pack.car_visual_owned().expect("skort visual");

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .expect("skort body mesh");
    let body = &visual.mesh_buffers[body_index];
    assert!(
        !body.colors.is_empty(),
        "skort body should be vertex-coloured"
    );
    let paint_vertices = body
        .colors
        .iter()
        .filter(|color| color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8)
        .count();
    assert!(
        paint_vertices * 5 >= body.colors.len(),
        "skort body needs at least 20% paint-red vertices for the garage paint picker \
         (found {paint_vertices} of {})",
        body.colors.len()
    );

    for label in ["FL", "FR", "RL", "RR"] {
        let wheel_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == format!("wheel_{label}"))
            .expect("skort wheel mesh");
        let wheel = &visual.mesh_buffers[wheel_index];
        assert!(
            !wheel.colors.is_empty(),
            "wheel {label} should be vertex-coloured"
        );
        assert!(
            wheel
                .colors
                .iter()
                .all(|color| color.iter().all(|channel| *channel <= 0.05)),
            "wheel {label} vertex colours should be dark"
        );
    }
}

#[test]
fn glb_scale_rejects_invalid_values() {
    let input = fixture_dir("fixtures/cars/skort/skort.glb");
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let error = bake_car_glb_with_livery_and_scale(
            &input,
            false,
            None,
            CarCategory::Road,
            None,
            None,
            None,
            scale,
        )
        .expect_err("invalid GLB scale should be rejected");
        assert!(
            format!("{error:#}").contains("scale"),
            "unexpected error: {error:#}"
        );
    }
}

#[test]
fn drift_glb_bake_applies_setup_and_differs_from_stock() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let setup_path = fixture_dir("fixtures/cars/mazda-rx7/drift-setup.json");
    let setup_bytes = std::fs::read(&setup_path).expect("drift setup JSON");
    let tuning: CarTuning = serde_json::from_slice(&setup_bytes).expect("drift tuning");

    let stock = bake_car_glb(&input, CarCategory::Road).expect("stock GLB bake failed");
    let drift = bake_car_glb_with_options(
        &input,
        false,
        None,
        CarCategory::Drift,
        Some(&tuning),
        Some("mazda-rx7-drift"),
    )
    .expect("drift GLB bake failed");

    let stock_pack = Pack::from_bytes(&stock).expect("stock pack failed validation");
    let drift_pack = Pack::from_bytes(&drift).expect("drift pack failed validation");
    let drift_manifest = drift_pack.manifest();

    assert_eq!(stock_pack.manifest().category, Some(CarCategory::Road));
    assert_eq!(stock_pack.manifest().differential, None);
    assert_eq!(drift_manifest.category, Some(CarCategory::Drift));
    assert_eq!(drift_manifest.differential, Some(1.0));
    assert_eq!(drift_manifest.id, "mazda-rx7-drift");
    assert_ne!(
        drift_manifest.source_hash,
        stock_pack.manifest().source_hash,
        "tuned source hash should differ from stock"
    );

    let physics = drift_pack.car_physics_owned().expect("drift physics");
    for wheel in physics.wheels.iter().filter(|wheel| !wheel.is_front) {
        assert!(
            (wheel.tire.friction_scale - 0.94).abs() < 1e-4,
            "rear friction scale should be 0.94, got {}",
            wheel.tire.friction_scale
        );
        assert!(
            (wheel.tire.relaxation_length - 0.38).abs() < 1e-4,
            "rear relaxation length should be 0.38, got {}",
            wheel.tire.relaxation_length
        );
        assert!(
            (wheel.tire.lateral.b - 8.0).abs() < 1e-4,
            "rear drift compound lateral b should be 8.0, got {}",
            wheel.tire.lateral.b
        );
        assert!(
            (wheel.tire.longitudinal.d - 0.80).abs() < 1e-4,
            "rear drift compound longitudinal d should be 0.80, got {}",
            wheel.tire.longitudinal.d
        );
        assert!(
            (wheel.suspension.spring_rate - 52_000.0).abs() < 1e-4,
            "rear spring rate should be 52000, got {}",
            wheel.suspension.spring_rate
        );
        assert!(
            (wheel.suspension.anti_roll - 10_000.0).abs() < 1e-4,
            "rear anti-roll should be 10000, got {}",
            wheel.suspension.anti_roll
        );
        assert!(
            (wheel.suspension.travel - 0.14).abs() < 1e-4,
            "rear travel should be 0.14, got {}",
            wheel.suspension.travel
        );
    }
    assert_eq!(physics.inertia, [660.0, 1_450.0, 470.0]);
    assert_eq!(physics.drivetrain.final_drive, 4.1);
    assert_eq!(physics.steering.max_angle, 1.2);
}

#[test]
fn drift_livery_bake_adds_transparent_overlay() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let setup_path = fixture_dir("fixtures/cars/mazda-rx7/drift-setup.json");
    let setup_bytes = std::fs::read(&setup_path).expect("drift setup JSON");
    let tuning: CarTuning = serde_json::from_slice(&setup_bytes).expect("drift tuning");

    let plain = bake_car_glb_with_options(
        &input,
        false,
        None,
        CarCategory::Drift,
        Some(&tuning),
        Some("mazda-rx7-drift"),
    )
    .expect("plain drift GLB bake failed");
    let plain_pack = Pack::from_bytes(&plain).expect("plain drift pack failed validation");
    let plain_visual = plain_pack.car_visual_owned().expect("plain drift visual");
    assert!(
        !plain_visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "body_livery"),
        "a bake without --livery must not add body_livery"
    );
    assert!(
        !plain_visual
            .materials
            .iter()
            .any(|material| material.name == "drift_livery"),
        "a bake without --livery must not add the drift material"
    );

    let liveried = bake_car_glb_with_livery(
        &input,
        false,
        None,
        CarCategory::Drift,
        Some(&tuning),
        Some("mazda-rx7-drift"),
        Some("drift"),
    )
    .expect("liveried drift GLB bake failed");
    let pack = Pack::from_bytes(&liveried).expect("liveried drift pack failed validation");
    assert_ne!(
        plain_pack.manifest().source_hash,
        pack.manifest().source_hash,
        "the livery marker should change source_hash"
    );

    assert!(
        !plain_visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "body_interior"),
        "plain drift bake must not emit body_interior"
    );
    assert_eq!(
        plain_visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name == "body")
            .count(),
        1,
        "plain drift bake must have exactly one merged body"
    );

    let visual = pack.car_visual_owned().expect("liveried visual");
    assert!(
        !visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "body_interior"),
        "liveried drift bake must not emit body_interior"
    );
    assert_eq!(
        visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name == "body")
            .count(),
        1,
        "liveried drift bake must have exactly one merged body"
    );
    let body = visual
        .meshes
        .iter()
        .find(|mesh| mesh.name == "body")
        .expect("body mesh");
    assert!(
        (body.material as usize) < visual.materials.len(),
        "body material reference is valid"
    );

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .expect("body mesh");
    let livery_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_livery")
        .expect("body_livery mesh");
    let livery = &visual.meshes[livery_index];
    assert_eq!(visual.mesh_buffers.len(), visual.meshes.len());
    let body_triangles = visual.mesh_buffers[body_index].indices.len() / 3;
    let livery_triangles = visual.mesh_buffers[livery_index].indices.len() / 3;
    assert!(
        livery_triangles > 0,
        "livery overlay should contain painted body triangles"
    );
    assert!(
        livery_triangles * 2 < body_triangles,
        "livery overlay must not duplicate non-paint body geometry \
         ({livery_triangles} of {body_triangles} triangles)"
    );
    assert!(
        (livery.material as usize) < visual.materials.len(),
        "livery material reference is valid"
    );

    let material = &visual.materials[livery.material as usize];
    assert_eq!(material.name, "drift_livery");
    assert_eq!(material.base_color, [1.0, 1.0, 1.0, 0.999]);
    assert!(!material.outline);
    let texture_index = material
        .base_color_texture
        .expect("livery material should use a base-colour texture");
    let texture = &visual.textures[texture_index as usize];
    assert_eq!(texture.mime, "image/png");
    assert_eq!(texture.width, 1024);
    assert_eq!(texture.height, 512);
    assert_eq!(texture.rgba8.len(), 1024 * 512 * 4);
    assert_eq!(texture.hash, sha256(&texture.rgba8));
    assert!(
        texture
            .rgba8
            .iter()
            .skip(3)
            .step_by(4)
            .any(|alpha| *alpha == 0),
        "generated livery texture should contain transparent pixels"
    );
    assert!(
        texture
            .rgba8
            .iter()
            .skip(3)
            .step_by(4)
            .any(|alpha| *alpha == 255),
        "generated livery texture should contain opaque pixels"
    );
}

#[test]
fn baked_drift_fixture_contains_livery() {
    let path = fixture_dir("fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima");
    let bytes = std::fs::read(&path).expect("drift fixture pack");
    let pack = Pack::from_bytes(&bytes).expect("drift fixture pack failed validation");
    let visual = pack.car_visual_owned().expect("drift fixture visual");
    assert!(
        visual.meshes.iter().any(|mesh| mesh.name == "body_livery"),
        "checked-in drift pack should include the livery overlay"
    );
    assert!(
        visual
            .materials
            .iter()
            .any(|material| material.name == "drift_livery"),
        "checked-in drift pack should include the drift livery material"
    );
    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .expect("checked-in drift pack body mesh");
    let livery_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_livery")
        .expect("checked-in drift livery mesh");
    let body_triangles = visual.mesh_buffers[body_index].indices.len() / 3;
    let livery_triangles = visual.mesh_buffers[livery_index].indices.len() / 3;
    assert!(
        livery_triangles > 0,
        "checked-in livery overlay should contain painted body triangles"
    );
    assert!(
        livery_triangles * 2 < body_triangles,
        "checked-in livery overlay must not duplicate non-paint body geometry \
         ({livery_triangles} of {body_triangles} triangles)"
    );
    assert!(
        !visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "body_interior"),
        "checked-in drift pack must not contain body_interior"
    );
    assert_eq!(
        visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name == "body")
            .count(),
        1,
        "checked-in drift pack must have exactly one merged body"
    );
    assert!(
        visual.meshes.iter().any(|mesh| mesh.name == "body_glass"),
        "checked-in drift pack should keep the glass mesh"
    );
    assert_eq!(
        visual.wheels.len(),
        4,
        "checked-in drift pack needs four wheels"
    );
    for label in ["FL", "FR", "RL", "RR"] {
        assert!(
            visual
                .meshes
                .iter()
                .any(|mesh| mesh.name == format!("wheel_{label}")),
            "checked-in drift pack should keep the {label} wheel mesh"
        );
    }
}

#[test]
fn glb_car_bake_embeds_shared_steering_wheel() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("GLB car bake failed");
    let pack = Pack::from_bytes(&bytes).expect("GLB car pack failed validation");
    let visual = pack.car_visual_owned().expect("GLB car visual");
    assert_eq!(visual.meshes.len(), visual.mesh_buffers.len());

    let wheel_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "steering_wheel")
        .expect("every GLB car pack should embed the steering_wheel mesh");
    let wheel = &visual.mesh_buffers[wheel_index];
    assert!(!wheel.positions.is_empty());
    assert!(!wheel.indices.is_empty());
    assert_eq!(wheel.normals.len(), wheel.positions.len());
    assert_eq!(wheel.colors.len(), wheel.positions.len());
    assert!(wheel.colors.iter().any(|color| *color != wheel.colors[0]));

    let material = &visual.materials[visual.meshes[wheel_index].material as usize];
    assert_eq!(material.name, "imported_steering_wheel");
    assert!(material.base_color_texture.is_none());
    assert!(
        visual
            .materials
            .iter()
            .all(|material| material.name != "GripLeather"
                && material.name != "TopCenterYellowBand"
                && material.name != "BrushedAluminum"
                && material.name != "DarkAnodizedHub"),
        "source wheel materials must not be added as unused pack materials"
    );
    assert!(
        visual.textures.iter().enumerate().all(|(index, _)| visual
            .materials
            .iter()
            .any(|material| material.base_color_texture == Some(index as u32))),
        "the bump-only leather image must not be imported as an unused texture"
    );

    let placement = visual
        .steering_wheel
        .expect("GLB car should carry a fallback steering wheel placement");
    assert!(placement.translation.iter().all(|value| value.is_finite()));
    assert!(placement
        .rotation_xyzw
        .iter()
        .all(|value| value.is_finite()));
    assert_eq!(placement.scale, [1.0, 1.0, 1.0]);
    assert!(
        (placement.translation[2] - (-0.17)).abs() < 1e-4,
        "RX7 fallback wheel z should be -0.17, got {}",
        placement.translation[2]
    );
    assert!(
        placement.translation[2] > -0.22,
        "RX7 fallback wheel should sit closer to the driver than the dial plane"
    );
    let bounds = pack.manifest().bounds;
    for axis in 0..3 {
        assert!(
            placement.translation[axis] >= bounds.min[axis] - 1e-3
                && placement.translation[axis] <= bounds.max[axis] + 1e-3,
            "fallback placement should sit inside the car bounds"
        );
    }
}

#[test]
fn checked_in_car_fixtures_include_steering_wheels() {
    let fixtures = [
        "fixtures/cars/minimal/pack.sima",
        "fixtures/cars/mazda-rx7/mazda-rx7.sima",
        "fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima",
        "fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima",
        "fixtures/cars/shelby-gt500/shelby-gt500.sima",
        "fixtures/cars/honda-s2000-gt/honda-s2000-gt.sima",
        "fixtures/cars/renault-clio-cup/renault-clio-cup.sima",
        "fixtures/cars/lotus-3-eleven/lotus-3-eleven.sima",
        "fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima",
        "fixtures/cars/skort/skort.sima",
        "fixtures/cars/sc-deckard-conejo/sc-deckard-conejo.sima",
        "fixtures/cars/67gp-cavallo-123/67gp-cavallo-123.sima",
        "fixtures/cars/67gp-guthrie-eagle/67gp-guthrie-eagle.sima",
        "fixtures/cars/67gp-kuiper-t81/67gp-kuiper-t81.sima",
        "fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima",
        "fixtures/cars/67gp-murasama-37a/67gp-murasama-37a.sima",
        "fixtures/cars/67gp-upping-ut19/67gp-upping-ut19.sima",
    ];
    for relative in fixtures {
        let bytes = std::fs::read(fixture_dir(relative))
            .unwrap_or_else(|error| panic!("failed to read {relative}: {error}"));
        let pack = Pack::from_bytes(&bytes)
            .unwrap_or_else(|error| panic!("{relative} failed validation: {error}"));
        let visual = pack
            .car_visual_owned()
            .unwrap_or_else(|error| panic!("{relative} visual: {error}"));
        let wheel_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "steering_wheel")
            .unwrap_or_else(|| panic!("{relative} should include a steering_wheel mesh"));
        assert!(
            !visual.mesh_buffers[wheel_index].positions.is_empty(),
            "{relative} steering_wheel mesh is empty"
        );
        let placement = visual
            .steering_wheel
            .unwrap_or_else(|| panic!("{relative} should include steering wheel placement"));
        assert!(
            placement.translation.iter().all(|value| value.is_finite()),
            "{relative} steering wheel placement must be finite"
        );
        assert!(
            placement
                .scale
                .iter()
                .all(|value| value.is_finite() && *value > 0.0),
            "{relative} steering wheel scale must be positive"
        );
        if relative.contains("/67gp-") {
            if let Some(calibrated) = pack
                .manifest()
                .calibration
                .as_ref()
                .and_then(|calibration| calibration.steering_wheel)
            {
                assert_eq!(placement.translation, calibrated.position);
                assert_eq!(placement.scale, [calibrated.scale; 3]);
            } else {
                assert!(
                    (placement.translation[1] - 0.545).abs() < 1e-4,
                    "{relative} GP67 wheel should sit at y=0.545"
                );
                assert!(
                    (placement.translation[2] - (-0.18)).abs() < 1e-4,
                    "{relative} GP67 wheel should sit at z=-0.18 between dash and driver"
                );
                assert!(
                    placement.translation[2] > -0.32 && placement.translation[2] < 0.16,
                    "{relative} GP67 wheel should be between the dash plane and driver eye"
                );
                assert_eq!(
                    placement.scale,
                    [0.9, 0.9, 0.9],
                    "{relative} GP67 wheel should be scaled to 0.9"
                );
            }
        }
        if !relative.contains("/minimal/") {
            let wheel_material = &visual.materials[visual.meshes[wheel_index].material as usize];
            assert_eq!(
                wheel_material.name, "imported_steering_wheel",
                "{relative} steering_wheel mesh should use the single imported wheel material"
            );
            assert!(wheel_material.base_color_texture.is_none());
            assert!(
                visual
                    .materials
                    .iter()
                    .all(|material| material.name != "GripLeather"),
                "{relative} must not include unused source wheel materials"
            );
        }
    }
}

#[test]
fn glb_import_skips_source_steering_wheel_node() {
    let input = fixture_dir("fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("GLB car bake failed");
    let pack = Pack::from_bytes(&bytes).expect("GLB car pack failed validation");
    let visual = pack.car_visual_owned().expect("GLB car visual");
    assert_eq!(
        visual.wheels.len(),
        4,
        "LOD_A_STEERING_WHEEL_mm_cab must not be treated as a road wheel"
    );
    assert_eq!(
        visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name == "steering_wheel")
            .count(),
        1,
        "only the shared steering wheel mesh should be embedded"
    );
}

#[test]
fn non_standard_source_glass_maps_to_standard_glass() {
    let input = fixture_dir("fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("GLB car bake failed");
    let pack = Pack::from_bytes(&bytes).expect("GLB car pack failed validation");
    let visual = pack.car_visual_owned().expect("GLB car visual");
    let glass_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_glass")
        .expect("body_glass mesh");
    let material = &visual.materials[visual.meshes[glass_index].material as usize];
    assert_eq!(material.name, "imported_glass");
    assert_eq!(material.base_color, [0.035, 0.045, 0.055, 0.32]);
    let glass = &visual.mesh_buffers[glass_index];
    assert!(!glass.colors.is_empty());
    for color in &glass.colors {
        for (actual, expected) in color.iter().zip([0.035, 0.045, 0.055]) {
            assert!(
                (actual - expected).abs() < 1e-5,
                "expected standard glass color {expected}, got {actual}"
            );
        }
    }
}

#[test]
fn mercedes_190e_fixture_is_paintable_and_complete() {
    let path = fixture_dir("fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima");
    let bytes = std::fs::read(&path).expect("mercedes fixture pack");
    let pack = Pack::from_bytes(&bytes).expect("mercedes pack failed validation");
    let manifest = pack.manifest();
    assert_eq!(manifest.id, "mercedes-190e-evo2");
    assert_eq!(manifest.category, Some(CarCategory::Road));
    assert_eq!(manifest.differential, Some(0.25));

    let physics = pack.car_physics_owned().expect("mercedes physics");
    assert_eq!(physics.mass, 1340.0);
    assert!((physics.wheelbase - 2.674).abs() < 0.01);
    assert!((physics.track_width[0] - 1.450).abs() < 0.01);
    assert_eq!(physics.wheels.len(), 4);
    assert!(physics.wheels[0].is_front && physics.wheels[1].is_front);
    assert!(physics.wheels[2].driven && physics.wheels[3].driven);
    assert_eq!(physics.drivetrain.gear_ratios.len(), 5);
    assert_eq!(physics.engine.redline_rpm, 7500.0);

    let visual = pack.car_visual_owned().expect("mercedes visual");
    assert_eq!(visual.wheels.len(), 4);
    assert!(visual.meshes.iter().any(|mesh| mesh.name == "body_glass"));
    assert!(visual
        .meshes
        .iter()
        .any(|mesh| mesh.name == "steering_wheel"));
    assert!(visual.steering_wheel.is_some());

    let cabin_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_cabin")
        .expect("mercedes cabin mesh");
    assert!(
        !visual.mesh_buffers[cabin_index].positions.is_empty(),
        "body_cabin should contain interior/cab geometry"
    );
    assert_eq!(
        visual.materials[visual.meshes[cabin_index].material as usize].name,
        "imported_cabin"
    );

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .expect("mercedes body mesh");
    let body = &visual.mesh_buffers[body_index];
    assert!(
        visual.materials[visual.meshes[body_index].material as usize]
            .base_color_texture
            .is_none(),
        "paintable body must be vertex-coloured, not textured"
    );
    let paint_vertices = body
        .colors
        .iter()
        .filter(|color| color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8)
        .count();
    assert!(
        paint_vertices * 5 >= body.colors.len(),
        "mercedes body must satisfy the renderer is_recolorable threshold \
         (found {paint_vertices} of {} paint vertices)",
        body.colors.len()
    );
}

#[allow(clippy::too_many_arguments)]
fn assert_fixture_paintable_and_complete(
    relative: &str,
    id: &str,
    mass: f32,
    wheelbase: f32,
    gear_count: usize,
    redline: f32,
    differential: f32,
    min_wheel_radius: f32,
) {
    let path = fixture_dir(relative);
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{relative}: {error}"));
    let pack = Pack::from_bytes(&bytes).unwrap_or_else(|error| panic!("{relative}: {error}"));
    let manifest = pack.manifest();
    assert_eq!(manifest.id, id);
    assert_eq!(manifest.category, Some(CarCategory::Road));
    assert_eq!(manifest.differential, Some(differential));

    let physics = pack.car_physics_owned().expect("physics");
    assert_eq!(physics.mass, mass);
    assert!((physics.wheelbase - wheelbase).abs() < 0.01);
    assert_eq!(physics.wheels.len(), 4);
    assert!(physics.wheels[0].is_front && physics.wheels[1].is_front);
    assert!(physics.wheels[2].driven && physics.wheels[3].driven);
    assert_eq!(physics.drivetrain.gear_ratios.len(), gear_count);
    assert_eq!(physics.engine.redline_rpm, redline);
    for wheel in &physics.wheels[0..2] {
        assert!(!wheel.driven);
    }
    for wheel in &physics.wheels[0..4] {
        assert!(
            wheel.radius >= min_wheel_radius,
            "{relative} wheel radius {} should include tyre geometry",
            wheel.radius
        );
        assert!(wheel.position[1] > 0.0);
    }

    let visual = pack.car_visual_owned().expect("visual");
    assert_eq!(visual.wheels.len(), 4);
    assert!(visual
        .wheels
        .iter()
        .all(|wheel| wheel.radius >= min_wheel_radius));
    assert!(visual.meshes.iter().any(|mesh| mesh.name == "body_glass"));
    assert!(visual
        .meshes
        .iter()
        .any(|mesh| mesh.name == "steering_wheel"));
    assert!(visual.steering_wheel.is_some());

    let cabin_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_cabin")
        .unwrap_or_else(|| panic!("{relative} cabin mesh"));
    assert!(!visual.mesh_buffers[cabin_index].positions.is_empty());
    assert_eq!(
        visual.materials[visual.meshes[cabin_index].material as usize].name,
        "imported_cabin"
    );

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .unwrap_or_else(|| panic!("{relative} body mesh"));
    assert!(
        visual.materials[visual.meshes[body_index].material as usize]
            .base_color_texture
            .is_none(),
        "{relative} paintable body must be vertex-coloured, not textured"
    );
    let body = &visual.mesh_buffers[body_index];
    let paint_vertices = body
        .colors
        .iter()
        .filter(|color| color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8)
        .count();
    assert!(
        paint_vertices * 5 >= body.colors.len(),
        "{relative} body must satisfy renderer is_recolorable threshold \
         (found {paint_vertices} of {} paint vertices)",
        body.colors.len()
    );
}

#[test]
fn fixture_packs_route_lens_and_non_lens_lights_to_separate_meshes() {
    for car in [
        "mercedes-190e-evo2",
        "shelby-gt500",
        "honda-s2000-gt",
        "renault-clio-cup",
        "lotus-3-eleven",
    ] {
        let glb = fixture_dir(&format!("fixtures/cars/{car}/{car}.glb"));
        let imported = asset_compiler::glb::import_car(&glb)
            .unwrap_or_else(|error| panic!("{car} GLB import: {error}"))
            .visual;
        let pack_path = fixture_dir(&format!("fixtures/cars/{car}/{car}.sima"));
        let bytes = std::fs::read(&pack_path).expect("fixture pack");
        let pack = Pack::from_bytes(&bytes).expect("fixture pack validation");
        let visual = pack.car_visual_owned().expect("fixture visual");
        let is_lights_mesh = |name: &str| name == "body_lights" || name.starts_with("body_lights_");
        let is_lens_mesh = |name: &str| name == "body_lens" || name.starts_with("body_lens_");
        let routed_names: Vec<&str> = imported
            .meshes
            .iter()
            .filter(|mesh| {
                mesh.name == "body_glass" || is_lights_mesh(&mesh.name) || is_lens_mesh(&mesh.name)
            })
            .map(|mesh| mesh.name.as_str())
            .collect();
        for mesh_name in routed_names {
            let imported_index = imported
                .meshes
                .iter()
                .position(|mesh| mesh.name == mesh_name)
                .unwrap_or_else(|| panic!("{car} imported {mesh_name}"));
            let packed_index = visual
                .meshes
                .iter()
                .position(|mesh| mesh.name == mesh_name)
                .unwrap_or_else(|| panic!("{car} packed {mesh_name}"));
            assert_eq!(
                visual.mesh_buffers[packed_index], imported.mesh_buffers[imported_index],
                "{car} packed {mesh_name} must match the updated GLB lens routing"
            );
        }
        let lens_indices: Vec<usize> = visual
            .meshes
            .iter()
            .enumerate()
            .filter(|(_, mesh)| is_lens_mesh(&mesh.name))
            .map(|(index, _)| index)
            .collect();
        let lights_indices: Vec<usize> = visual
            .meshes
            .iter()
            .enumerate()
            .filter(|(_, mesh)| is_lights_mesh(&mesh.name))
            .map(|(index, _)| index)
            .collect();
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
            "{car} lights texture groups"
        );
        let lens_index = lens_indices[0];
        assert_eq!(visual.meshes[lens_index].name, "body_lens");
        let lens = &visual.mesh_buffers[lens_index];
        for &index in lens_indices.iter().chain(lights_indices.iter()) {
            let mesh = &visual.mesh_buffers[index];
            assert_eq!(mesh.positions.len(), mesh.colors.len());
            assert_eq!(mesh.positions.len(), mesh.uvs.len());
        }
        let lens_material = &visual.materials[visual.meshes[lens_index].material as usize];
        assert_eq!(lens_material.name, "imported_lens");
        assert_eq!(lens_material.base_color, [1.0, 1.0, 1.0, 1.0]);
        assert!(!lens_material.outline);
        if let Some(&lights_index) = lights_indices.first() {
            assert_eq!(visual.meshes[lights_index].name, "body_lights");
            let lights_material = &visual.materials[visual.meshes[lights_index].material as usize];
            assert_eq!(lights_material.name, "imported_lights");
            assert!(!lights_material.outline);
        }

        match car {
            "renault-clio-cup" => {
                let lens_texture = lens_material
                    .base_color_texture
                    .expect("Clio body_lens must reference the car_windows atlas");
                let lights_atlas_material =
                    &visual.materials[visual.meshes[lights_indices[0]].material as usize];
                assert_eq!(lights_atlas_material.name, "imported_lights");
                let lights_texture = lights_atlas_material
                    .base_color_texture
                    .expect("Clio lights atlas must reference a texture");
                assert!(visual.textures.get(lens_texture as usize).is_some());
                assert!(visual.textures.get(lights_texture as usize).is_some());
                assert_ne!(lens_texture, lights_texture);
                assert!(
                    lens.colors.iter().any(|color| {
                        color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8
                    }),
                    "Clio body_lens must contain red car_windows lens colours"
                );
                assert!(
                    lens.colors.iter().any(|color| {
                        color[2] > 0.2 && color[2] > color[0] * 1.1 && color[2] >= color[1]
                    }),
                    "Clio body_lens must contain cool/blue car_windows lens colours"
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
                let boot_vertices: Vec<([f32; 3], [f32; 3])> = lens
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
                    .map(|(position, color)| (*position, *color))
                    .collect();
                assert!(
                    boot_vertices.iter().any(|(position, _)| position[0] > 0.0)
                        && boot_vertices.iter().any(|(position, _)| position[0] < 0.0),
                    "Clio TAILLIGHT_LENS_BOOT strip must keep both rear cluster pieces in body_lens"
                );
                assert!(
                    boot_vertices.iter().any(|(_, color)| is_brake(color)),
                    "Clio TAILLIGHT_LENS_BOOT strip red colours must route into body_lens for brake split"
                );
                assert!(
                    boot_vertices.iter().any(|(_, color)| is_reverse(color)),
                    "Clio TAILLIGHT_LENS_BOOT strip teal colours must route into body_lens for reverse split"
                );
                assert_eq!(
                    lens.positions.len(),
                    514,
                    "Clio body_lens must hold only taillight lens vertices and no headlight lens vertices"
                );
                let glass_index = visual
                    .meshes
                    .iter()
                    .position(|mesh| mesh.name == "body_glass")
                    .expect("Clio body_glass mesh");
                let headlight_glass = visual.mesh_buffers[glass_index]
                    .colors
                    .iter()
                    .filter(|&&color| color == [0.35, 0.38, 0.40])
                    .count();
                assert!(
                    headlight_glass > 0,
                    "Clio headlight lens vertices must route to body_glass with the light headlight tint"
                );

                // BODY_mm_lights joins body_lens_2 on the lights atlas so the
                // renderer splits its neutral-grey reverse and dark-red brake
                // triangles out of the full textured cluster geometry.
                let body_lens_index = lens_indices[1];
                assert_eq!(visual.meshes[body_lens_index].name, "body_lens_2");
                let body_lens_material =
                    &visual.materials[visual.meshes[body_lens_index].material as usize];
                assert_eq!(body_lens_material.name, "imported_lens_2");
                assert_eq!(
                    body_lens_material.base_color_texture,
                    Some(lights_texture),
                    "Clio BODY_mm_lights body_lens must reference the lights atlas"
                );
                let body_lens = &visual.mesh_buffers[body_lens_index];
                assert!(
                    body_lens.colors.iter().any(|color| {
                        let max = color[0].max(color[1]).max(color[2]);
                        let min = color[0].min(color[1]).min(color[2]);
                        !(color[0] > 0.05 && color[0] > color[1] * 1.5 && color[0] > color[2] * 1.5)
                            && max - min < 0.15
                            && color[0] > 0.20
                    }),
                    "Clio BODY_mm_lights body_lens must contain neutral-grey reverse colours"
                );
                assert!(
                    body_lens.colors.iter().any(|color| {
                        color[0] > 0.05 && color[0] > color[1] * 1.5 && color[0] > color[2] * 1.5
                    }),
                    "Clio BODY_mm_lights body_lens must contain dark-red brake colours"
                );

                // The high-mounted BRAKES_BOOT lamp is an untextured opaque red
                // brake lens in body_lens_3.
                let brake_index = lens_indices[2];
                assert_eq!(visual.meshes[brake_index].name, "body_lens_3");
                let brake_material =
                    &visual.materials[visual.meshes[brake_index].material as usize];
                assert_eq!(brake_material.name, "imported_lens_3");
                assert!(
                    brake_material.base_color_texture.is_none(),
                    "Clio high brake lamp must be untextured"
                );
                assert!(
                    visual.mesh_buffers[brake_index]
                        .colors
                        .iter()
                        .all(|color| *color == [0.45, 0.04, 0.02]),
                    "Clio high brake lamp must carry opaque red brake vertex colours"
                );
            }
            "honda-s2000-gt" => {
                let lights_material =
                    &visual.materials[visual.meshes[lights_indices[0]].material as usize];
                let lights_texture = lights_material
                    .base_color_texture
                    .expect("S2000 body_lights must reference its lights atlas");
                assert!(visual.textures.get(lights_texture as usize).is_some());
                assert_eq!(
                    lens_material.base_color_texture,
                    Some(lights_texture),
                    "S2000 BODY_mm_lights body_lens must reference the lights atlas"
                );
                let red_index = lens_indices[1];
                assert_eq!(visual.meshes[red_index].name, "body_lens_2");
                let red_material = &visual.materials[visual.meshes[red_index].material as usize];
                assert_eq!(red_material.name, "imported_lens_2");
                assert!(
                    red_material.base_color_texture.is_none(),
                    "S2000 blank taillight lens group must not sample the lights atlas"
                );
                let red = &visual.mesh_buffers[red_index];
                assert!(
                    red.colors.iter().all(|color| *color == [0.45, 0.04, 0.02]),
                    "S2000 blank taillight/brake lens group must use opaque red colours"
                );
                let body_index = visual
                    .meshes
                    .iter()
                    .position(|mesh| mesh.name == "body")
                    .expect("S2000 body mesh");
                let rear_start = visual.meshes[body_index].bounds.max[2] - 0.35;
                let red_brake_triangles = red
                    .indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter(|triangle| {
                        triangle.iter().all(|&vertex| {
                            let color = red.colors[vertex as usize];
                            let rear = red.positions[vertex as usize][2] >= rear_start;
                            rear && color[0] > 0.12
                                && color[0] > color[1] * 1.5
                                && color[1] > color[2] * 1.1
                                && color[1] < 0.35
                        })
                    })
                    .count();
                assert!(
                    red_brake_triangles > 0,
                    "S2000 untextured lens must contain rear red-orange brake-light triangles"
                );
                let glass_index = visual
                    .meshes
                    .iter()
                    .position(|mesh| mesh.name == "body_glass")
                    .expect("S2000 body_glass mesh");
                assert!(
                    visual.mesh_buffers[glass_index].colors.iter().all(|color| {
                        !(color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8)
                    }),
                    "S2000 taillight lens red tint must be gone from body_glass"
                );
            }
            _ => {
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
                    let lights_material =
                        &visual.materials[visual.meshes[lights_indices[0]].material as usize];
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
                    lens.colors
                        .iter()
                        .any(|color| color[0] > 0.2 && color[1] > 0.1),
                    "{car} body_lens must preserve visible lens colours"
                );

                // Per-side BRAKES_LEFT/RIGHT lamps join the untextured opaque
                // red brake lens group (body_lens_2).
                let brake_index = lens_indices[1];
                assert_eq!(visual.meshes[brake_index].name, "body_lens_2");
                let brake_material =
                    &visual.materials[visual.meshes[brake_index].material as usize];
                assert_eq!(brake_material.name, "imported_lens_2");
                assert!(
                    brake_material.base_color_texture.is_none(),
                    "{car} side brake lamps must be untextured"
                );
                let brake = &visual.mesh_buffers[brake_index];
                assert!(!brake.positions.is_empty());
                assert!(
                    brake
                        .colors
                        .iter()
                        .all(|color| *color == [0.45, 0.04, 0.02]),
                    "{car} side brake lamps must carry opaque red brake vertex colours"
                );
            }
        }
    }
}

#[test]
fn road_fixture_packs_use_textured_wheel_atlas_with_vertex_body() {
    for car in [
        "mercedes-190e-evo2",
        "shelby-gt500",
        "honda-s2000-gt",
        "renault-clio-cup",
        "lotus-3-eleven",
    ] {
        let path = fixture_dir(&format!("fixtures/cars/{car}/{car}.sima"));
        let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{car}: {error}"));
        let pack = Pack::from_bytes(&bytes).unwrap_or_else(|error| panic!("{car}: {error}"));
        let visual = pack.car_visual_owned().expect("car visual");

        let body_indices: Vec<usize> = visual
            .meshes
            .iter()
            .enumerate()
            .filter(|(_, mesh)| mesh.name == "body")
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            body_indices.len(),
            1,
            "{car} must keep exactly one merged body mesh"
        );
        let body_index = body_indices[0];
        let body_material = &visual.materials[visual.meshes[body_index].material as usize];
        assert_eq!(body_material.name, "imported_body");
        assert!(
            body_material.base_color_texture.is_none(),
            "{car} body must stay vertex-coloured with no base-colour texture"
        );

        let wheel_index = visual
            .meshes
            .iter()
            .position(|mesh| mesh.name == "wheel_FL")
            .unwrap_or_else(|| panic!("{car} wheel_FL mesh"));
        let wheel_material = &visual.materials[visual.meshes[wheel_index].material as usize];
        assert_eq!(wheel_material.name, "imported_wheel");
        let texture_index = wheel_material
            .base_color_texture
            .unwrap_or_else(|| panic!("{car} imported_wheel must carry the wheel atlas"));
        let atlas = visual
            .textures
            .get(texture_index as usize)
            .unwrap_or_else(|| panic!("{car} wheel atlas texture index"));
        assert!(
            atlas.name.starts_with("wheel_atlas_"),
            "{car} imported_wheel must reference the wheel atlas, got {}",
            atlas.name
        );
        assert!(
            atlas
                .rgba8
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255),
            "{car} opaque wheel atlas must not contain low source alpha"
        );
        let wheel = &visual.mesh_buffers[wheel_index];
        assert!(
            wheel
                .uvs
                .iter()
                .all(|uv| uv.iter().all(|value| *value >= 0.0 && *value <= 1.0)),
            "{car} wheel UVs must be remapped inside the wheel atlas"
        );
    }
}

#[test]
fn shelby_gt500_fixture_is_paintable_and_complete() {
    assert_fixture_paintable_and_complete(
        "fixtures/cars/shelby-gt500/shelby-gt500.sima",
        "shelby-gt500",
        1760.0,
        2.7428257,
        4,
        6000.0,
        0.35,
        0.25,
    );
}

#[test]
fn honda_s2000_gt_fixture_is_paintable_and_complete() {
    assert_fixture_paintable_and_complete(
        "fixtures/cars/honda-s2000-gt/honda-s2000-gt.sima",
        "honda-s2000-gt",
        1250.0,
        2.408302,
        6,
        8300.0,
        0.50,
        0.25,
    );
}

#[test]
fn lotus_3_eleven_fixture_is_paintable_and_complete() {
    assert_fixture_paintable_and_complete(
        "fixtures/cars/lotus-3-eleven/lotus-3-eleven.sima",
        "lotus-3-eleven",
        900.0,
        2.4151456,
        6,
        7500.0,
        0.35,
        0.30,
    );
}

#[test]
fn lancia_delta_evo2_fixture_uses_generic_vertex_colour_layout() {
    let path = fixture_dir("fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima");
    let bytes = std::fs::read(&path).expect("lancia fixture pack");
    let pack = Pack::from_bytes(&bytes).expect("lancia pack failed validation");
    let manifest = pack.manifest();
    assert_eq!(manifest.id, "lancia-delta-evo2");
    assert_eq!(manifest.category, Some(CarCategory::Road));
    assert_eq!(manifest.differential, Some(0.45));
    assert_eq!(manifest.stats.textures, 0);
    let calibration = manifest
        .calibration
        .as_ref()
        .expect("lancia calibration must be baked");
    assert!(calibration.cockpit_camera.is_some());
    assert!(calibration.bonnet_camera.is_some());
    assert!(calibration.collision_box.is_some());
    assert!(calibration.steering_wheel.is_some());

    let physics = pack.car_physics_owned().expect("lancia physics");
    assert_eq!(physics.mass, 1340.0);
    assert_eq!(physics.drivetrain.drive_layout, DriveLayout::All);
    assert_eq!(
        physics.drivetrain.gear_ratios,
        vec![3.5, 2.176, 1.523, 1.156, 0.916]
    );
    assert_eq!(physics.drivetrain.final_drive, 3.111);
    assert_eq!(physics.engine.redline_rpm, 6500.0);
    assert_eq!(physics.wheels.len(), 4);
    assert!(physics.wheels.iter().all(|wheel| wheel.driven));
    assert!(physics.wheels[0].is_front && physics.wheels[1].is_front);
    assert!(!physics.wheels[2].is_front && !physics.wheels[3].is_front);
    assert!(physics.wheels[0].position[0] < 0.0 && physics.wheels[1].position[0] > 0.0);
    assert!(physics.wheels[0].position[2] < 0.0 && physics.wheels[2].position[2] > 0.0);
    assert!((physics.wheelbase - 2.47737).abs() < 0.01);
    assert!((physics.track_width[0] - 1.4006).abs() < 0.01);
    assert!((physics.track_width[1] - 1.4006).abs() < 0.01);
    for wheel in &physics.wheels {
        assert!(
            wheel.radius >= 0.29 && wheel.radius <= 0.30,
            "wheel {} radius {} should match the 0.297 m wheel",
            wheel.name,
            wheel.radius
        );
    }

    let visual = pack.car_visual_owned().expect("lancia visual");
    assert_eq!(visual.wheels.len(), 4);
    assert!(visual.textures.is_empty());
    assert!(visual.meshes.iter().any(|mesh| mesh.name == "body"));
    assert!(visual.meshes.iter().any(|mesh| mesh.name == "body_glass"));
    assert!(visual
        .meshes
        .iter()
        .any(|mesh| mesh.name == "steering_wheel"));
    assert!(!visual.meshes.iter().any(|mesh| mesh.name == "body_cabin"));
    assert!(visual
        .materials
        .iter()
        .any(|material| material.name == "imported_glass"));
    assert!(visual
        .materials
        .iter()
        .any(|material| material.name == "imported_wheel"));

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .expect("lancia body mesh");
    let body = &visual.mesh_buffers[body_index];
    let paint_vertices = body
        .colors
        .iter()
        .filter(|color| color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8)
        .count();
    assert!(
        paint_vertices * 5 >= body.colors.len(),
        "lancia body needs at least 20% paint-red vertices (found {paint_vertices} of {})",
        body.colors.len()
    );
    assert!(
        body.colors
            .iter()
            .any(|color| color[1] > 0.25 && color[2] > 0.25 && color[0] > 0.25),
        "DETAILS COLOR_0 trim/grey vertex colours must survive into the merged body"
    );

    // The source WHEEL mesh is shared by four WHEEL_* nodes: the paired
    // left/right orientation meshes are shared in the pack instead of being
    // duplicated per corner.
    assert_eq!(
        visual.wheels[0].mesh, visual.wheels[2].mesh,
        "FL and RL share the left wheel geometry"
    );
    assert_eq!(
        visual.wheels[1].mesh, visual.wheels[3].mesh,
        "FR and RR share the right wheel geometry"
    );
    assert_ne!(visual.wheels[0].mesh, visual.wheels[1].mesh);
    assert_eq!(
        visual
            .meshes
            .iter()
            .filter(|mesh| mesh.name.starts_with("wheel_"))
            .count(),
        2
    );
    let wheel_index = visual.wheels[0].mesh as usize;
    let wheel = &visual.mesh_buffers[wheel_index];
    assert!(
        wheel
            .colors
            .iter()
            .any(|color| color[0] > 0.15 && color[0] < 0.3 && color[2] > 0.15),
        "wheel COLOR_0 rim colour must survive the bake"
    );
    assert!(
        wheel
            .colors
            .iter()
            .any(|color| color.iter().all(|channel| *channel < 0.05)),
        "wheel COLOR_0 dark tyre colour must survive the bake"
    );

    let glass_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_glass")
        .expect("lancia body_glass mesh");
    for color in &visual.mesh_buffers[glass_index].colors {
        for (actual, expected) in color.iter().zip([0.035, 0.045, 0.055]) {
            assert!(
                (actual - expected).abs() < 1e-5,
                "expected standard glass colour {expected}, got {actual}"
            );
        }
    }
}

#[test]
fn renault_clio_cup_fixture_is_fwd_paintable_and_complete() {
    let path = fixture_dir("fixtures/cars/renault-clio-cup/renault-clio-cup.sima");
    let bytes = std::fs::read(&path).expect("clio fixture pack");
    let pack = Pack::from_bytes(&bytes).expect("clio pack failed validation");
    let manifest = pack.manifest();
    assert_eq!(manifest.id, "renault-clio-cup");
    assert_eq!(manifest.category, Some(CarCategory::Road));
    assert_eq!(manifest.differential, Some(0.60));

    let physics = pack.car_physics_owned().expect("clio physics");
    assert_eq!(physics.mass, 1060.0);
    assert_eq!(physics.drivetrain.drive_layout, DriveLayout::Front);
    assert!((physics.wheelbase - 2.5954936).abs() < 0.01);
    assert!((physics.track_width[0] - 1.6917146).abs() < 0.01);
    assert!((physics.track_width[1] - 1.6917146).abs() < 0.01);
    assert_eq!(physics.wheels.len(), 4);
    assert!(physics.wheels[0].is_front && physics.wheels[1].is_front);
    assert!(!physics.wheels[2].is_front && !physics.wheels[3].is_front);
    assert!(physics.wheels[0].driven && physics.wheels[1].driven);
    assert!(!physics.wheels[2].driven && !physics.wheels[3].driven);
    assert_eq!(physics.drivetrain.gear_ratios.len(), 6);
    assert_eq!(physics.engine.redline_rpm, 8000.0);
    for wheel in &physics.wheels {
        assert!(
            wheel.radius >= 0.30,
            "clio wheel radius {} should include tyre geometry",
            wheel.radius
        );
        assert!(wheel.position[1] > 0.0);
    }
    assert!(physics.wheels[0].position[0] < 0.0 && physics.wheels[1].position[0] > 0.0);
    assert!(physics.wheels[2].position[0] < 0.0 && physics.wheels[3].position[0] > 0.0);
    assert!(physics.wheels[0].position[2] < 0.0 && physics.wheels[2].position[2] > 0.0);

    let visual = pack.car_visual_owned().expect("clio visual");
    assert_eq!(visual.wheels.len(), 4);
    assert!(visual.wheels.iter().all(|wheel| wheel.radius >= 0.30));
    assert!(visual.meshes.iter().any(|mesh| mesh.name == "body_glass"));
    assert!(visual
        .meshes
        .iter()
        .any(|mesh| mesh.name == "steering_wheel"));
    assert!(visual.steering_wheel.is_some());

    let cabin_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_cabin")
        .expect("clio cabin mesh");
    assert!(!visual.mesh_buffers[cabin_index].positions.is_empty());
    assert_eq!(
        visual.materials[visual.meshes[cabin_index].material as usize].name,
        "imported_cabin"
    );

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .expect("clio body mesh");
    assert!(
        visual.materials[visual.meshes[body_index].material as usize]
            .base_color_texture
            .is_none(),
        "clio paintable body must be vertex-coloured, not textured"
    );
    let body = &visual.mesh_buffers[body_index];
    let paint_vertices = body
        .colors
        .iter()
        .filter(|color| color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8)
        .count();
    assert!(
        paint_vertices * 5 >= body.colors.len(),
        "clio body must satisfy renderer is_recolorable threshold \
         (found {paint_vertices} of {} paint vertices)",
        body.colors.len()
    );
}

#[test]
fn glb_import_recognizes_rotor_nodes_with_wheel_material_as_wheels() {
    let input = fixture_dir("fixtures/cars/lotus-3-eleven/lotus-3-eleven.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("lotus GLB bake failed");
    let pack = Pack::from_bytes(&bytes).expect("lotus pack failed validation");
    let visual = pack.car_visual_owned().expect("lotus visual");
    assert_eq!(visual.wheels.len(), 4);
    for wheel in &visual.wheels {
        assert!(
            wheel.radius >= 0.30,
            "lotus wheel {} radius {} should include the full corner assembly",
            wheel.name,
            wheel.radius
        );
    }
    for name in ["wheel_FL", "wheel_FR", "wheel_RL", "wheel_RR"] {
        assert!(
            visual.meshes.iter().any(|mesh| mesh.name == name),
            "lotus should emit {name}"
        );
    }
    let physics = pack.car_physics_owned().expect("lotus physics");
    assert_eq!(physics.drivetrain.drive_layout, DriveLayout::Rear);
    assert!(physics.wheels[0].position[0] < 0.0);
    assert!(physics.wheels[1].position[0] > 0.0);
    assert!(physics.wheels[0].position[2] < 0.0);
    assert!(physics.wheels[2].position[2] > 0.0);
}

#[test]
fn glb_import_keeps_exterior_paint_glass_node_out_of_body_glass() {
    let input = fixture_dir("fixtures/cars/renault-clio-cup/renault-clio-cup.glb");
    let bytes = bake_car_glb(&input, CarCategory::Road).expect("clio GLB bake failed");
    let pack = Pack::from_bytes(&bytes).expect("clio pack failed validation");
    let visual = pack.car_visual_owned().expect("clio visual");
    let glass_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body_glass")
        .expect("clio body_glass mesh");
    let glass = &visual.mesh_buffers[glass_index];
    let max_y = glass
        .positions
        .iter()
        .map(|position| position[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max_y < 1.35,
        "clio GLASS_FRONT_mm_ext (painted roof trim, y up to 1.361) must not enter body_glass; glass max y was {max_y}"
    );
}

#[test]
fn glb_drive_layout_cli_sets_drivetrain_and_driven_flags() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let dir = temp_test_dir("glb-drive-layout");
    let plain_bytes = bake_car_glb(&input, CarCategory::Road).expect("plain GLB bake failed");
    let plain_pack = Pack::from_bytes(&plain_bytes).expect("plain pack failed validation");
    let plain_hash = plain_pack.manifest().source_hash;
    let plain_physics = plain_pack.car_physics_owned().expect("plain physics");
    assert_eq!(plain_physics.drivetrain.drive_layout, DriveLayout::Rear);

    for (name, layout, front_driven, rear_driven) in [
        ("front", DriveLayout::Front, true, false),
        ("rear", DriveLayout::Rear, false, true),
        ("all", DriveLayout::All, true, true),
    ] {
        let out_path = dir.join(format!("{name}.sima"));
        let output = run_asset_compiler(&[
            "bake-glb".as_ref(),
            input.as_os_str(),
            out_path.as_os_str(),
            "--category".as_ref(),
            "road".as_ref(),
            "--drive-layout".as_ref(),
            name.as_ref(),
        ]);
        assert!(
            output.status.success(),
            "drive layout {name} bake failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = std::fs::read(&out_path).expect("layout pack");
        let pack = Pack::from_bytes(&bytes).expect("layout pack failed validation");
        let physics = pack.car_physics_owned().expect("layout physics");
        assert_eq!(physics.drivetrain.drive_layout, layout);
        for wheel in &physics.wheels {
            let expected = if wheel.is_front {
                front_driven
            } else {
                rear_driven
            };
            assert_eq!(
                wheel.driven, expected,
                "{name} layout wheel {} driven flag",
                wheel.name
            );
        }
        if layout == DriveLayout::Rear {
            assert_eq!(
                pack.manifest().source_hash,
                plain_hash,
                "default rear layout must preserve the plain source hash"
            );
        } else {
            assert_ne!(
                pack.manifest().source_hash,
                plain_hash,
                "{name} layout must change source_hash"
            );
        }
    }

    let invalid_path = dir.join("invalid.sima");
    let invalid = run_asset_compiler(&[
        "bake-glb".as_ref(),
        input.as_os_str(),
        invalid_path.as_os_str(),
        "--category".as_ref(),
        "road".as_ref(),
        "--drive-layout".as_ref(),
        "awd".as_ref(),
    ]);
    assert!(!invalid.status.success());
    let stderr = String::from_utf8_lossy(&invalid.stderr);
    assert!(
        stderr.contains("drive layout"),
        "unexpected invalid layout error: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn run_asset_compiler(args: &[&std::ffi::OsStr]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_asset-compiler"))
        .args(args)
        .output()
        .expect("run asset-compiler")
}

fn temp_test_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lapster-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn bake_glb_calibration_cli_round_trips_and_changes_hash() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let dir = temp_test_dir("glb-calibration");
    let calibration_json = serde_json::json!({
        "cockpit_camera": {
            "eye": [0.1, 1.2, 0.3],
            "target": [0.1, 1.1, -20.0],
            "fov_y": 1.0
        },
        "bonnet_camera": {
            "eye": [0.0, 1.0, -0.5],
            "target": [0.0, 0.9, -20.0],
            "fov_y": 1.0
        },
        "dash": {
            "speed": [0.1, 0.2, 0.3],
            "rpm": [0.0, -0.05, -0.01],
            "gear": [0.0, 0.0, 0.0]
        },
        "collision_box": {
            "half_width": 0.9,
            "half_length": 2.1,
            "center_x": 0.0,
            "center_z": 0.1
        }
    });
    let calibration_bytes = serde_json::to_vec(&calibration_json).expect("calibration JSON");
    let calibration_path = dir.join("calibration.json");
    std::fs::write(&calibration_path, &calibration_bytes).expect("write calibration");

    let calibrated_path = dir.join("calibrated.sima");
    let output = run_asset_compiler(&[
        "bake-glb".as_ref(),
        input.as_os_str(),
        calibrated_path.as_os_str(),
        "--category".as_ref(),
        "road".as_ref(),
        "--calibration".as_ref(),
        calibration_path.as_os_str(),
    ]);
    assert!(
        output.status.success(),
        "calibrated bake failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let calibrated_bytes = std::fs::read(&calibrated_path).expect("calibrated pack");
    let calibrated_pack =
        Pack::from_bytes(&calibrated_bytes).expect("calibrated pack failed validation");
    let expected: CarCalibration =
        serde_json::from_slice(&calibration_bytes).expect("expected calibration");
    assert_eq!(calibrated_pack.manifest().calibration, Some(expected));

    let plain_bytes = bake_car_glb(&input, CarCategory::Road).expect("plain GLB bake failed");
    let plain_pack = Pack::from_bytes(&plain_bytes).expect("plain pack failed validation");
    assert_eq!(plain_pack.manifest().calibration, None);
    let source_bytes = std::fs::read(&input).expect("GLB source bytes");
    assert_eq!(
        plain_pack.manifest().source_hash,
        sha256(&source_bytes),
        "a bake without calibration must keep the existing source hash"
    );
    assert_ne!(
        calibrated_pack.manifest().source_hash,
        plain_pack.manifest().source_hash,
        "calibration bytes must change source_hash"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bake_glb_calibration_cli_rejects_invalid_values() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let dir = temp_test_dir("glb-calibration-invalid");
    let cases = [
        serde_json::json!({
            "collision_box": {
                "half_width": 0.0,
                "half_length": 2.0,
                "center_x": 0.0,
                "center_z": 0.0
            }
        }),
        serde_json::json!({
            "collision_box": {
                "half_width": 1.0,
                "half_length": -2.0,
                "center_x": 0.0,
                "center_z": 0.0
            }
        }),
        serde_json::json!({
            "cockpit_camera": {
                "eye": [0.0, 1.0, 0.0],
                "target": [0.0, 1.0, -5.0],
                "fov_y": 0.0
            }
        }),
    ];
    for (index, calibration) in cases.iter().enumerate() {
        let calibration_path = dir.join(format!("invalid-{index}.json"));
        std::fs::write(
            &calibration_path,
            serde_json::to_vec(calibration).expect("invalid calibration JSON"),
        )
        .expect("write invalid calibration");
        let out_path = dir.join(format!("invalid-{index}.sima"));
        let output = run_asset_compiler(&[
            "bake-glb".as_ref(),
            input.as_os_str(),
            out_path.as_os_str(),
            "--category".as_ref(),
            "road".as_ref(),
            "--calibration".as_ref(),
            calibration_path.as_os_str(),
        ]);
        assert!(
            !output.status.success(),
            "invalid calibration case {index} should be rejected"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("calibration"),
            "unexpected error for invalid calibration case {index}: {stderr}"
        );
        assert!(
            !out_path.exists(),
            "invalid calibration case {index} must not write a pack"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn glb_car_bake_calibration_places_steering_wheel() {
    let input = fixture_dir("fixtures/cars/mazda-rx7/mazda-rx7.glb");
    let dir = temp_test_dir("glb-steering-calibration");
    let calibration_json = serde_json::json!({
        "steering_wheel": {
            "position": [0.12, 0.94, -0.48],
            "rotation_deg": [10.0, -20.0, 30.0],
            "scale": 1.1
        }
    });
    let calibration_bytes = serde_json::to_vec(&calibration_json).expect("calibration JSON");
    let calibration_path = dir.join("calibration.json");
    std::fs::write(&calibration_path, &calibration_bytes).expect("write calibration");
    let out_path = dir.join("calibrated.sima");
    let output = run_asset_compiler(&[
        "bake-glb".as_ref(),
        input.as_os_str(),
        out_path.as_os_str(),
        "--category".as_ref(),
        "road".as_ref(),
        "--calibration".as_ref(),
        calibration_path.as_os_str(),
    ]);
    assert!(
        output.status.success(),
        "calibrated bake failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = std::fs::read(&out_path).expect("calibrated pack");
    let pack = Pack::from_bytes(&bytes).expect("calibrated pack failed validation");
    let manifest = pack.manifest();
    let expected: CarCalibration =
        serde_json::from_slice(&calibration_bytes).expect("expected calibration");
    assert_eq!(manifest.calibration, Some(expected));
    let calibration = manifest
        .calibration
        .as_ref()
        .and_then(|calibration| calibration.steering_wheel)
        .expect("manifest keeps steering_wheel calibration");
    assert_eq!(calibration.position, [0.12, 0.94, -0.48]);
    assert_eq!(calibration.rotation_deg, [10.0, -20.0, 30.0]);
    assert_eq!(calibration.scale, 1.1);

    let visual = pack.car_visual_owned().expect("calibrated visual");
    let placement = visual
        .steering_wheel
        .expect("visual placement should be baked");
    assert_eq!(placement.translation, calibration.position);
    assert_eq!(placement.scale, [1.1, 1.1, 1.1]);
    let expected_rotation = Quat::from_rotation_z(30.0f32.to_radians())
        * Quat::from_rotation_y((-20.0f32).to_radians())
        * Quat::from_rotation_x(10.0f32.to_radians());
    let actual = Quat::from_xyzw(
        placement.rotation_xyzw[0],
        placement.rotation_xyzw[1],
        placement.rotation_xyzw[2],
        placement.rotation_xyzw[3],
    );
    assert!(
        actual.dot(expected_rotation).abs() > 0.9999,
        "rotation should apply Rz * Ry * Rx: actual={actual:?} expected={expected_rotation:?}"
    );

    let plain = bake_car_glb(&input, CarCategory::Road).expect("plain GLB bake failed");
    let plain_pack = Pack::from_bytes(&plain).expect("plain pack failed validation");
    assert_ne!(
        pack.manifest().source_hash,
        plain_pack.manifest().source_hash,
        "steering wheel calibration bytes must change source_hash"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn set_category_preserves_chunks_and_sets_category() {
    let dir = fixture_dir("fixtures/cars/minimal");
    let original = bake_car(&dir).expect("car bake failed");
    let before = Pack::from_bytes(&original).expect("original pack parses");
    assert_eq!(before.manifest().category, Some(CarCategory::Road));

    let updated = set_category(&original, CarCategory::Gp67).expect("category rewrite");
    let after = Pack::from_bytes(&updated).expect("rewritten pack parses");
    assert_eq!(after.manifest().category, Some(CarCategory::Gp67));

    for kind in [ChunkKind::Physics, ChunkKind::Visual] {
        let before_bytes = before.chunk_bytes(kind).expect("before chunk");
        let after_bytes = after.chunk_bytes(kind).expect("after chunk");
        assert_eq!(before_bytes, after_bytes, "chunk {kind} bytes changed");
        assert_eq!(
            sim_asset::sha256(before_bytes),
            sim_asset::sha256(after_bytes),
            "chunk {kind} hash changed"
        );
    }
    assert_eq!(
        before
            .manifest()
            .chunks
            .iter()
            .map(|chunk| chunk.hash)
            .collect::<Vec<_>>(),
        after
            .manifest()
            .chunks
            .iter()
            .map(|chunk| chunk.hash)
            .collect::<Vec<_>>(),
        "manifest chunk hashes changed"
    );
    assert_eq!(before.manifest().stats, after.manifest().stats);
}

#[test]
fn car_source_requires_category() {
    let source = std::fs::read_to_string(fixture_dir("fixtures/cars/minimal/car.json"))
        .expect("minimal car source");
    let mut value: serde_json::Value = serde_json::from_str(&source).expect("car source JSON");
    value
        .as_object_mut()
        .expect("car source object")
        .remove("category");

    let dir = std::env::temp_dir().join(format!(
        "lapster-car-without-category-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp car directory");
    std::fs::write(
        dir.join("car.json"),
        serde_json::to_vec(&value).expect("car source bytes"),
    )
    .expect("car source write");

    let error = bake_car(&dir).expect_err("car bake without category should fail");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        format!("{error:#}").contains("category"),
        "unexpected error: {error:#}"
    );
}

#[test]
fn track_bake_is_deterministic_and_round_trips() {
    let dir = fixture_dir("fixtures/tracks/minimal");
    let first = bake_track(&dir).expect("track bake failed");
    let second = bake_track(&dir).expect("second track bake failed");
    assert_eq!(first, second);

    let pack = Pack::from_bytes(&first).expect("track pack failed validation");
    assert_eq!(pack.kind(), AssetKind::Track);
    assert_eq!(pack.manifest().category, None);

    let metadata = pack.track_metadata_owned().expect("metadata load failed");
    assert_eq!(metadata.name, "Minimal Test Track");
    assert_eq!(metadata.spawns.len(), 1);
    assert!(metadata.start_grid.is_empty());
    assert_eq!(metadata.surfaces.len(), 3);
    assert_eq!(metadata.sectors.len(), 2);

    let collision = pack.track_collision_owned().expect("collision load failed");
    assert_eq!(collision.surface_ids.len(), collision.indices.len() / 3);
    assert!(collision.indices.len() >= 18);

    let visual = pack.track_visual_owned().expect("visual load failed");
    assert_eq!(visual.meshes.len(), 8);
    assert_eq!(visual.mesh_buffers.len(), 8);
    assert_eq!(visual.materials.len(), 7);
    assert_eq!(visual.textures.len(), 1);
    assert_eq!(visual.textures[0].width, 64);
    assert_eq!(visual.textures[0].height, 64);
    assert_eq!(visual.textures[0].rgba8.len(), 64 * 64 * 4);
}

#[test]
fn glb_track_bake_is_deterministic_and_round_trips() {
    let dir = fixture_dir("fixtures/tracks/drift-sketchfab");
    let first = bake_glb_track(&dir).expect("GLB track bake failed");
    let second = bake_glb_track(&dir).expect("second GLB track bake failed");
    assert_eq!(first, second);

    let pack = Pack::from_bytes(&first).expect("GLB track pack failed validation");
    assert_eq!(pack.kind(), AssetKind::Track);

    let metadata = pack.track_metadata_owned().expect("metadata load failed");
    assert_eq!(metadata.name, "Drift Tracks");
    assert_eq!(metadata.spawns.len(), 1);
    assert_eq!(metadata.start_grid.len(), 6);
    assert_eq!(metadata.surfaces.len(), 5);
    assert_eq!(metadata.surfaces[0].name, "asphalt");
    let race = pack
        .track_race_owned()
        .expect("race accessor")
        .expect("drift race data");
    assert_eq!(race.version, RACE_DATA_VERSION);
    assert_eq!(race.layout.layout_id, "drift-course");
    assert_eq!(race.layout.points.len(), 257);
    assert_eq!(race.start_finish.position, race.layout.points[0]);
    assert_eq!(race.sectors.len(), 4);
    let wall = metadata
        .surfaces
        .iter()
        .find(|surface| surface.name == "wall")
        .expect("wall surface");
    assert_eq!(wall.id, 4);

    let collision = pack.track_collision_owned().expect("collision load failed");
    assert_eq!(collision.surface_ids.len(), collision.indices.len() / 3);
    assert!(collision.indices.len() / 3 > 1000);

    let kerb = metadata
        .surfaces
        .iter()
        .find(|surface| surface.name == "kerb")
        .expect("kerb surface");
    let mut kerb_triangles = 0;
    for (index, triangle) in collision.indices.chunks(3).enumerate() {
        if collision.surface_ids[index] != kerb.id {
            continue;
        }
        let a = Vec3::from_array(collision.vertices[triangle[0] as usize]);
        let b = Vec3::from_array(collision.vertices[triangle[1] as usize]);
        let c = Vec3::from_array(collision.vertices[triangle[2] as usize]);
        let normal = (b - a).cross(c - a).normalize();
        assert!(
            normal.y.abs() > 0.3,
            "mountable kerb collision should not contain vertical walls"
        );
        kerb_triangles += 1;
    }
    assert!(kerb_triangles > 0);

    let visual = pack.track_visual_owned().expect("visual load failed");
    assert_eq!(visual.meshes.len(), 12);
    assert_eq!(visual.mesh_buffers.len(), 12);
    assert_eq!(visual.textures.len(), 10);
    assert_eq!(visual.materials.len(), 10);
    assert!(visual
        .materials
        .iter()
        .any(|material| material.base_color_texture.is_some()));
    for material in &visual.materials {
        if let Some(index) = material.base_color_texture {
            assert!((index as usize) < visual.textures.len());
        }
    }
    for texture in &visual.textures {
        assert_eq!(
            texture.rgba8.len(),
            texture.width as usize * texture.height as usize * 4
        );
    }

    let road = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "Drift Track_Drift_Track_Albedo_0")
        .expect("Drift Track road mesh");
    let road = &visual.mesh_buffers[road];
    let t1_seam = road
        .positions
        .iter()
        .zip(&road.uvs)
        .filter(|(position, _)| {
            (position[0] + 118.855).abs() < 0.05 && (position[2] + 41.014).abs() < 0.05
        })
        .map(|(_, uv)| uv[1])
        .collect::<Vec<_>>();
    assert!(
        t1_seam.len() >= 2,
        "expected both sides of the T1 road UV seam"
    );
    for v in t1_seam {
        assert!(
            (v - 0.5349).abs() < 0.001,
            "T1 lane marking UV seam should be continuous, got {v}"
        );
    }
}

#[test]
fn skidpad_fixture_has_baked_textures() {
    let path = fixture_dir("fixtures/tracks/skidpad05/pack.sima");
    let bytes = std::fs::read(&path).expect("skidpad pack");
    let pack = Pack::from_bytes(&bytes).expect("skidpad pack failed validation");
    let visual = pack.track_visual_owned().expect("visual load failed");
    assert_eq!(visual.textures.len(), 10);
    assert!(visual
        .materials
        .iter()
        .any(|material| material.name == "GrassMat" && material.base_color_texture.is_some()));
    assert!(visual
        .materials
        .iter()
        .any(|material| material.name == "transition" && material.base_color_texture.is_some()));
    for texture in &visual.textures {
        assert!(texture.width <= 512 && texture.height <= 512);
        assert_eq!(
            texture.rgba8.len(),
            texture.width as usize * texture.height as usize * 4
        );
    }
}

#[test]
fn skidpad_fixture_includes_solid_wall_collision() {
    let path = fixture_dir("fixtures/tracks/skidpad05/pack.sima");
    let bytes = std::fs::read(&path).expect("skidpad pack");
    let pack = Pack::from_bytes(&bytes).expect("skidpad pack failed validation");
    let metadata = pack.track_metadata_owned().expect("metadata load failed");
    assert_eq!(metadata.start_grid.len(), 4);
    let spawn = metadata.spawns[0].clone();
    assert_eq!(metadata.start_grid[0].position, spawn.position);
    assert_eq!(metadata.start_grid[0].rotation_xyzw, spawn.rotation_xyzw);
    for pair in metadata.start_grid.windows(2) {
        let a = Vec3::from_array(pair[0].position);
        let b = Vec3::from_array(pair[1].position);
        assert!(
            ((b - a).length() - 8.0).abs() < 1e-4,
            "first-row bay spacing should be 8 m"
        );
    }
    let wall_id = metadata
        .surfaces
        .iter()
        .find(|surface| surface.name.eq_ignore_ascii_case("wall"))
        .map(|surface| surface.id)
        .expect("skidpad wall surface");
    let collision = pack.track_collision_owned().expect("collision load failed");
    let wall_triangles = collision
        .surface_ids
        .iter()
        .filter(|surface| **surface == wall_id)
        .count();
    assert!(
        wall_triangles > 20_000,
        "expected solid wall triangles, found {wall_triangles}"
    );
}

#[test]
fn rejects_bad_pack_header() {
    let bytes = bake_car(&fixture_dir("fixtures/cars/minimal")).expect("car bake failed");

    let mut bad_magic = bytes.clone();
    bad_magic[0] ^= 0xff;
    assert!(matches!(
        Pack::from_bytes(&bad_magic),
        Err(PackError::BadMagic)
    ));

    let mut bad_version = bytes.clone();
    bad_version[4..6].copy_from_slice(&(PACK_FORMAT_VERSION + 1).to_le_bytes());
    assert!(matches!(
        Pack::from_bytes(&bad_version),
        Err(PackError::UnsupportedVersion(_))
    ));

    let mut bad_manifest_offset = bytes.clone();
    bad_manifest_offset[8..16].copy_from_slice(&(PACK_HEADER_SIZE as u64 + 1).to_le_bytes());
    assert!(matches!(
        Pack::from_bytes(&bad_manifest_offset),
        Err(PackError::MisalignedManifest { .. })
    ));

    let truncated = &bytes[..bytes.len() - 1];
    assert!(matches!(
        Pack::from_bytes(truncated),
        Err(PackError::LengthMismatch { .. })
    ));
}

#[test]
fn rejects_corrupt_chunk_without_reading_it() {
    let bytes = bake_track(&fixture_dir("fixtures/tracks/minimal")).expect("track bake failed");
    let offset = {
        let pack = Pack::from_bytes(&bytes).expect("track pack failed validation");
        pack.manifest().chunks[1].offset as usize
    };
    let mut corrupt = bytes;
    corrupt[offset] ^= 0xff;
    assert!(matches!(
        Pack::from_bytes(&corrupt),
        Err(PackError::HashMismatch { .. })
    ));
}
