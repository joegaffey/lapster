#![recursion_limit = "256"]

mod camera;
mod chase;
#[cfg(feature = "xr-external")]
mod external;
mod garage;
mod grass;
mod paint;
mod particles;
mod presentation;
mod renderer;
mod scene;
mod tuning;
mod vegetation;

use wasm_bindgen::prelude::*;

use crate::camera::Camera;
use crate::chase::ChaseAnimation;
use crate::paint::{palette_for, FALLBACK_PALETTE};
use crate::particles::{ParticleInstance, ParticleSystem};
use crate::presentation::{MeshSink, PresentationTarget, RendererSet};
use crate::renderer::{CarShadowMode, EnvironmentShadowMode};
pub use crate::renderer::{ExternalView, PassStats};
use crate::scene::{
    CarRig, CockpitNeedleSource, GarageBay, LineVertex, MeshData, MeshVertex, Scene, SceneTexture,
    SteeringWheelPlacement,
};
use crate::tuning::{
    CameraShot, GpuTuning, ParticleTuning, SkyTuning, TerrainTuning, TuningConfig,
};
use glam::{Mat4, Quat, Vec3};
use sim_core::{
    CollisionBox, Controls, PhysicsTuning, RaceTracker, TrackCollider, Vehicle, VehicleState,
    WheelState, FIXED_DT,
};
use sim_types::snapshot_state as snapshot;
use sim_types::{CarCalibration, CarTuning, RaceData, SpawnPoint, SNAPSHOT_STATE_FLOATS};
use std::collections::HashMap;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

struct StyleCar {
    transform: Mat4,
    bounds: sim_types::Aabb,
}

struct StyleDrive {
    vehicle: Vehicle,
    rig: CarRig,
    previous_state: VehicleState,
    accumulator: f32,
    last_time: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeDetail {
    High,
    Low,
    Cards,
}

impl TreeDetail {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "high" => Some(Self::High),
            "low" => Some(Self::Low),
            "cards" => Some(Self::Cards),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
            Self::Cards => "cards",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VegetationTier {
    Low,
    Medium,
    High,
}

impl VegetationTier {
    fn parse(value: &str) -> Self {
        match value {
            "low" => Self::Low,
            "high" => Self::High,
            // Preserve the old `set_vegetation_tier` behaviour for unknown
            // values (medium: near + mid, no far).
            _ => Self::Medium,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    fn conifer_quality(self) -> crate::vegetation::ConiferQuality {
        match self {
            Self::Low => crate::vegetation::ConiferQuality::Low,
            Self::Medium => crate::vegetation::ConiferQuality::Medium,
            Self::High => crate::vegetation::ConiferQuality::High,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeStyle {
    Conifer,
    Legacy,
}

impl TreeStyle {
    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "legacy" | "old" | "broadleaf" => Some(Self::Legacy),
            "conifer" | "new" => Some(Self::Conifer),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Conifer => "conifer",
            Self::Legacy => "legacy",
        }
    }
}

fn mesh_index_by_name(scene: &Scene, name: &str) -> Option<usize> {
    scene.meshes.iter().position(|mesh| mesh.name == name)
}

fn tree_mesh_indices(scene: &Scene) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
    let mut high = Vec::new();
    let mut low = Vec::new();
    let mut cards = Vec::new();
    for (index, mesh) in scene.meshes.iter().enumerate() {
        if !mesh.name.starts_with("tree_") {
            continue;
        }
        if mesh.name.starts_with("tree_cards") {
            cards.push(index);
        } else if mesh.name.ends_with("_high") {
            high.push(index);
        } else if mesh.name.ends_with("_low") {
            low.push(index);
        }
    }
    (high, low, cards)
}

fn set_tree_visibility(
    renderer: &mut impl MeshSink,
    high: &[usize],
    low: &[usize],
    cards: &[usize],
    detail: TreeDetail,
) {
    for &index in high {
        renderer.set_mesh_visible(index, detail == TreeDetail::High);
    }
    for &index in low {
        renderer.set_mesh_visible(index, detail == TreeDetail::Low);
    }
    for &index in cards {
        renderer.set_mesh_visible(index, detail == TreeDetail::Cards);
    }
}

#[wasm_bindgen]
pub struct TrackViewer {
    renderer: renderer::Renderer,
    debug_info: String,
    initial_camera: Camera,
    camera: Camera,
    vegetation: Option<scene::VegetationGroups>,
    vegetation_tier: VegetationTier,
    tree_style: TreeStyle,
    style_car: Option<StyleCar>,
    style_drive: Option<StyleDrive>,
    tree_high_meshes: Vec<usize>,
    tree_low_meshes: Vec<usize>,
    tree_card_meshes: Vec<usize>,
    tree_detail: TreeDetail,
    track_blend: f32,
    racing_line_mesh: Option<usize>,
    racing_line_visible: bool,
}

#[wasm_bindgen]
impl TrackViewer {
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        pack_bytes: js_sys::Uint8Array,
    ) -> Result<TrackViewer, JsValue> {
        Self::create_internal(canvas, pack_bytes, false, None).await
    }

    pub async fn create_style(
        canvas: web_sys::HtmlCanvasElement,
        pack_bytes: js_sys::Uint8Array,
    ) -> Result<TrackViewer, JsValue> {
        Self::create_internal(canvas, pack_bytes, true, None).await
    }

    pub async fn create_style_with_car(
        canvas: web_sys::HtmlCanvasElement,
        pack_bytes: js_sys::Uint8Array,
        car_pack_bytes: js_sys::Uint8Array,
    ) -> Result<TrackViewer, JsValue> {
        Self::create_internal(canvas, pack_bytes, true, Some(car_pack_bytes.to_vec())).await
    }

    async fn create_internal(
        canvas: web_sys::HtmlCanvasElement,
        pack_bytes: js_sys::Uint8Array,
        style_spike: bool,
        car_bytes: Option<Vec<u8>>,
    ) -> Result<TrackViewer, JsValue> {
        let bytes = pack_bytes.to_vec();
        let pack = sim_asset::Pack::from_bytes(&bytes).map_err(js_error)?;
        if pack.kind() != sim_types::AssetKind::Track {
            return Err(JsValue::from_str("expected a track pack"));
        }
        let visual = pack.track_visual_owned().map_err(js_error)?;
        let metadata = pack.track_metadata_owned().map_err(js_error)?;
        let collision = pack.track_collision_owned().map_err(js_error)?;
        let manifest = pack.manifest().clone();
        drop(pack);

        let car = if let Some(bytes) = car_bytes {
            let car_pack = sim_asset::Pack::from_bytes(&bytes).map_err(js_error)?;
            if car_pack.kind() != sim_types::AssetKind::Car {
                return Err(JsValue::from_str("expected a car pack"));
            }
            let visual = car_pack.car_visual_owned().map_err(js_error)?;
            let physics = car_pack.car_physics_owned().map_err(js_error)?;
            Some((visual, physics))
        } else {
            None
        };

        let scene = match (style_spike, car.as_ref()) {
            (true, Some((car_visual, _))) => Scene::build_style_spike_with_car(
                &visual, &metadata, &collision, &manifest, car_visual,
            ),
            (true, None) => Scene::build_style_spike(&visual, &metadata, &collision, &manifest),
            (false, _) => Scene::build(&visual, &metadata, &collision, &manifest),
        }
        .map_err(|error| JsValue::from_str(&error))?;
        let car_physics = car.map(|(_, physics)| physics);
        Self::create_from_scene(canvas, scene, &metadata, &collision, car_physics).await
    }

    async fn create_from_scene(
        canvas: web_sys::HtmlCanvasElement,
        scene: Scene,
        metadata: &sim_types::TrackMetadata,
        collision: &sim_types::TrackCollision,
        car_physics: Option<sim_types::CarPhysics>,
    ) -> Result<TrackViewer, JsValue> {
        let debug_info = scene.debug_info.clone();
        let (tree_high_meshes, tree_low_meshes, tree_card_meshes) = tree_mesh_indices(&scene);
        let vegetation = scene.vegetation.clone();
        let style_car_transform = scene.style_car_transform;
        let style_car = style_car_transform
            .zip(scene.style_car_bounds)
            .map(|(transform, bounds)| StyleCar { transform, bounds });
        let style_rig = scene.car_rig.clone();
        let racing_line_mesh = mesh_index_by_name(&scene, "racing_line");
        let camera = scene.camera;
        let shadow_focus = camera.target;
        let (collision_center, region_half) = track_region(collision, metadata);
        let region_center = metadata
            .spawns
            .first()
            .map(|spawn| spawn.position)
            .unwrap_or(collision_center);
        let collider = TrackCollider::from_collision(collision, metadata);
        let ground_y = collider
            .raycast(
                Vec3::new(region_center[0], region_center[1] + 100.0, region_center[2]),
                Vec3::NEG_Y,
                300.0,
            )
            .map(|hit| hit.point.y)
            .unwrap_or(region_center[1]);
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);
        let mut renderer =
            renderer::Renderer::new(canvas, width, height, scene, &GpuTuning::default()).await?;
        renderer.set_lines_visible(false);
        renderer.set_baked_region(collision_center, region_half, ground_y);
        renderer.set_shadow_focus(shadow_focus, TRACK_SHADOW_EXTENT);
        set_tree_visibility(
            &mut renderer,
            &tree_high_meshes,
            &tree_low_meshes,
            &tree_card_meshes,
            TreeDetail::High,
        );
        let style_drive = if let (Some(car_physics), Some(transform), Some(rig)) =
            (car_physics, style_car_transform, style_rig.as_ref())
        {
            let (_, rotation, translation) = transform.to_scale_rotation_translation();
            let spawn = sim_types::SpawnPoint {
                name: "style".to_string(),
                position: translation.to_array(),
                rotation_xyzw: rotation.to_array(),
            };
            let mut vehicle = Vehicle::new(car_physics, collider.clone(), &spawn);
            for _ in 0..500 {
                vehicle.step(Controls::default());
            }
            let previous_state = vehicle.state;
            let mut drive = StyleDrive {
                vehicle,
                rig: rig.clone(),
                previous_state,
                accumulator: 0.0,
                last_time: None,
            };
            update_style_car_rig(
                &mut renderer,
                &drive.rig,
                drive.vehicle.state.position,
                drive.vehicle.state.rotation,
                &drive.vehicle.state,
                0.0,
                false,
            );
            drive.previous_state = drive.vehicle.state;
            Some(drive)
        } else {
            None
        };
        let mut viewer = TrackViewer {
            renderer,
            debug_info,
            initial_camera: camera,
            camera,
            vegetation,
            vegetation_tier: VegetationTier::High,
            tree_style: TreeStyle::Conifer,
            style_car,
            style_drive,
            tree_high_meshes,
            tree_low_meshes,
            tree_card_meshes,
            tree_detail: TreeDetail::High,
            track_blend: crate::scene::DEFAULT_TRACK_BLEND,
            racing_line_mesh,
            racing_line_visible: true,
        };
        // The default style is the exact conifer, so hide the old static
        // near/mid/far broadleaf meshes from the first frame.
        viewer.apply_vegetation_visibility();
        Ok(viewer)
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        self.renderer.resize(width, height);
    }

    pub fn render(&mut self) -> Result<(), JsValue> {
        self.renderer.render()
    }

    pub fn debug_info(&self) -> String {
        self.debug_info.clone()
    }

    pub fn camera_info(&self) -> String {
        camera_json(&self.camera)
    }

    pub fn set_track_blend_mode(&mut self, mode: &str) -> Result<(), JsValue> {
        self.track_blend = match mode {
            // 0.0 is reserved for non-blend meshes, so off uses 0.5 to keep
            // the always-hard tarmac/dirt cut while skipping the grass blend.
            "off" => 0.5,
            "dither" => 1.0,
            "soft" => 2.0,
            "hard" => 3.0,
            _ => return Err(JsValue::from_str("expected off, dither, soft, or hard")),
        };
        self.renderer.set_track_blend_mode(self.track_blend);
        Ok(())
    }

    pub fn track_blend_mode(&self) -> String {
        match self.renderer.track_blend_mode() {
            mode if mode > 2.5 => "hard".to_string(),
            mode if mode > 1.5 => "soft".to_string(),
            mode if mode > 0.5 => "dither".to_string(),
            _ => "off".to_string(),
        }
    }

    pub fn tree_detail(&self) -> String {
        self.tree_detail.as_str().to_string()
    }

    pub fn set_tree_detail(&mut self, detail: &str) -> Result<(), JsValue> {
        let next = TreeDetail::parse(detail)
            .ok_or_else(|| JsValue::from_str("expected high, low, or cards"))?;
        if next == self.tree_detail {
            return Ok(());
        }
        self.tree_detail = next;
        let tree_high_meshes = std::mem::take(&mut self.tree_high_meshes);
        let tree_low_meshes = std::mem::take(&mut self.tree_low_meshes);
        let tree_card_meshes = std::mem::take(&mut self.tree_card_meshes);
        set_tree_visibility(
            &mut self.renderer,
            &tree_high_meshes,
            &tree_low_meshes,
            &tree_card_meshes,
            next,
        );
        self.tree_high_meshes = tree_high_meshes;
        self.tree_low_meshes = tree_low_meshes;
        self.tree_card_meshes = tree_card_meshes;
        Ok(())
    }

    pub fn racing_line_visible(&self) -> bool {
        self.racing_line_visible
    }

    pub fn set_racing_line_visible(&mut self, visible: bool) {
        self.racing_line_visible = visible;
        if let Some(index) = self.racing_line_mesh {
            self.renderer.set_mesh_visible(index, visible);
        }
    }

    pub fn set_environment_shadow_mode(&mut self, mode: &str) {
        self.renderer
            .set_environment_shadow_mode(environment_shadow_mode(mode));
    }

    pub fn environment_shadow_mode(&self) -> String {
        environment_shadow_mode_name(self.renderer.environment_shadow_mode()).to_string()
    }

    pub fn set_car_shadow_mode(&mut self, mode: &str) {
        self.renderer
            .set_car_shadow_mode(car_shadow_mode(mode), false);
    }

    pub fn set_debug_lines_visible(&mut self, visible: bool) {
        self.renderer.set_lines_visible(visible);
    }

    pub fn set_grass_texture_enabled(&mut self, enabled: bool) {
        self.renderer.set_grass_texture_enabled(enabled);
    }

    pub fn set_grass_shader_enabled(&mut self, enabled: bool) {
        self.renderer.set_grass_shader_enabled(enabled);
    }

    pub fn set_terrain_tuning(&mut self, variety: f32, paint_mix: f32) {
        self.renderer
            .set_terrain_tuning(&TerrainTuning { variety, paint_mix });
    }

    pub fn set_sky_tuning(&mut self, cloud_cover: f32, softness: f32) {
        self.renderer.set_sky_tuning(&SkyTuning {
            cloud_cover,
            softness,
        });
    }

    pub fn set_vegetation_tier(&mut self, tier: &str) {
        self.vegetation_tier = VegetationTier::parse(tier);
        self.renderer
            .set_conifer_quality(self.vegetation_tier.conifer_quality());
        self.apply_vegetation_visibility();
    }

    fn apply_vegetation_visibility(&mut self) {
        let Some(groups) = &self.vegetation else {
            return;
        };
        // Conifer mode hides the old static near/mid/far broadleaf meshes so
        // the in-place A/B only compares the two instanced tree styles.
        let (near, mid, far) = if self.tree_style == TreeStyle::Conifer {
            (false, false, false)
        } else {
            match self.vegetation_tier {
                VegetationTier::Low => (true, false, false),
                VegetationTier::Medium => (true, true, false),
                VegetationTier::High => (true, true, true),
            }
        };
        for &index in &groups.near {
            self.renderer.set_mesh_visible(index, near);
        }
        for &index in &groups.mid {
            self.renderer.set_mesh_visible(index, mid);
        }
        for &index in &groups.far {
            self.renderer.set_mesh_visible(index, far);
        }
    }

    /// Switch the mass-tree style and the static near/mid/far visibility in
    /// place (no reload). Accepts `"legacy"`/`"old"`/`"broadleaf"` and
    /// `"conifer"`/`"new"`.
    pub fn set_tree_style(&mut self, style: &str) -> Result<(), JsValue> {
        let style = TreeStyle::parse(style)
            .ok_or_else(|| JsValue::from_str("expected conifer/new or legacy/old/broadleaf"))?;
        self.tree_style = style;
        self.renderer.set_tree_style(style == TreeStyle::Legacy);
        self.apply_vegetation_visibility();
        Ok(())
    }

    pub fn style_camera_tuning(&self) -> String {
        serde_json::to_string(&TuningConfig::default().camera).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn set_camera_fov(&mut self, fov_y: f32) {
        self.camera.fov_y = fov_y.clamp(0.1, 3.0);
        self.renderer.set_camera(self.camera);
    }

    pub fn style_car_info(&self) -> String {
        let Some(car) = &self.style_car else {
            return "null".to_string();
        };
        let (position, rotation, speed_kph, rpm, gear) = if let Some(drive) = &self.style_drive {
            let state = &drive.vehicle.state;
            (
                state.position,
                state.rotation,
                state.velocity.length() * 3.6,
                state.engine_rpm,
                state.gear,
            )
        } else {
            let (_, rotation, translation) = car.transform.to_scale_rotation_translation();
            (translation, rotation, 0.0, 0.0, 0)
        };
        let forward = rotation * Vec3::NEG_Z;
        let right = rotation * Vec3::X;
        let up = rotation * Vec3::Y;
        serde_json::json!({
            "position": position.to_array(),
            "forward": forward.to_array(),
            "right": right.to_array(),
            "up": up.to_array(),
            "speedKph": speed_kph,
            "rpm": rpm,
            "gear": gear,
            "bounds": {
                "min": car.bounds.min,
                "max": car.bounds.max,
            },
        })
        .to_string()
    }

    pub fn update_car(
        &mut self,
        time_seconds: f64,
        throttle: f32,
        brake: f32,
        steering: f32,
        handbrake: f32,
        cockpit: bool,
    ) -> Result<(), JsValue> {
        let Some(drive) = &mut self.style_drive else {
            return Ok(());
        };
        let dt = match drive.last_time {
            Some(last) => ((time_seconds - last).max(0.0) as f32).min(0.05),
            None => 0.0,
        };
        drive.last_time = Some(time_seconds);
        drive.accumulator += dt;
        let controls = Controls {
            steering: steering.clamp(-1.0, 1.0),
            throttle: throttle.clamp(0.0, 1.0),
            brake: brake.clamp(0.0, 1.0),
            clutch: 0.0,
            gear: auto_gear(drive.vehicle.state.velocity.length()),
            handbrake: handbrake.clamp(0.0, 1.0),
        };
        let mut steps = 0;
        while drive.accumulator >= FIXED_DT && steps < 25 {
            drive.previous_state = drive.vehicle.state;
            drive.vehicle.step(controls);
            drive.accumulator -= FIXED_DT;
            steps += 1;
        }
        if steps == 25 && drive.accumulator > FIXED_DT {
            drive.accumulator = 0.0;
        }
        let alpha = (drive.accumulator / FIXED_DT).clamp(0.0, 1.0);
        let position = drive
            .previous_state
            .position
            .lerp(drive.vehicle.state.position, alpha);
        let rotation = drive
            .previous_state
            .rotation
            .slerp(drive.vehicle.state.rotation, alpha)
            .normalize();
        update_style_car_rig(
            &mut self.renderer,
            &drive.rig,
            position,
            rotation,
            &drive.vehicle.state,
            brake,
            cockpit,
        );
        self.renderer.set_shadow_focus(
            [position.x, position.y + 0.5, position.z],
            TRACK_SHADOW_EXTENT,
        );
        Ok(())
    }

    pub fn reset_car(&mut self) {
        let Some(drive) = &mut self.style_drive else {
            return;
        };
        drive.vehicle.reset();
        for _ in 0..500 {
            drive.vehicle.step(Controls::default());
        }
        drive.previous_state = drive.vehicle.state;
        drive.accumulator = 0.0;
        drive.last_time = None;
        let position = drive.vehicle.state.position;
        let rotation = drive.vehicle.state.rotation;
        update_style_car_rig(
            &mut self.renderer,
            &drive.rig,
            position,
            rotation,
            &drive.vehicle.state,
            0.0,
            false,
        );
        self.renderer.set_shadow_focus(
            [position.x, position.y + 0.5, position.z],
            TRACK_SHADOW_EXTENT,
        );
    }

    pub fn style_info(&self) -> String {
        let quality = self.renderer.conifer_quality();
        let active_instances = self.renderer.tree_mass_active_instances();
        let active_trees = if self.tree_style == TreeStyle::Conifer {
            active_instances / crate::vegetation::CONIFER_CARDS_PER_TREE as u32
        } else {
            0
        };
        // Conifers always draw the fixed two-card cross: every active tree is
        // "near" and there is no far billboard tier.
        let near_trees = active_trees;
        let far_trees = 0u32;
        let visible_triangles = active_instances * 2;
        serde_json::json!({
            "backend": self.renderer.backend(),
            "surfaceFormat": self.renderer.surface_format(),
            "treeStyle": self.tree_style.as_str(),
            "vegetationTier": self.vegetation_tier.as_str(),
            "vegetation": self.vegetation.as_ref().map(|groups| serde_json::json!({
                "trees": groups.trees,
                "bushes": groups.bushes,
                "candidates": groups.candidates,
                "nearMeshes": groups.near.len(),
                "midMeshes": groups.mid.len(),
                "farMeshes": groups.far.len(),
            })),
            "mass": {
                "trees": {
                    "maxLayers": self.renderer.tree_mass_max_layers(),
                    "requestedLayers": self.renderer.tree_mass_requested_layers(),
                    "coniferActiveLayers": self.renderer.conifer_active_layers(),
                    "coniferQuality": quality.as_str(),
                    "maxDistance": quality.max_distance(),
                    "nearTrees": near_trees,
                    "farTrees": far_trees,
                    "nearCards": near_trees * 2,
                    "farCards": far_trees,
                    "activeTrees": active_trees,
                    "visibleTriangles": visible_triangles,
                    "instances": self.renderer.tree_mass_instance_count(),
                    "coniferInstances": self.renderer.tree_mass_instance_count(),
                    "legacyInstances": self.renderer.legacy_tree_mass_instance_count(),
                    "activeInstances": active_instances,
                    "style": self.tree_style.as_str(),
                },
                "bushes": {
                    "maxLayers": self.renderer.bush_mass_max_layers(),
                    "instances": self.renderer.bush_mass_instance_count(),
                    "activeInstances": self.renderer.bush_mass_active_instances(),
                },
            },
        })
        .to_string()
    }

    pub fn set_tree_mass(&mut self, layers: u32) -> u32 {
        self.renderer.set_tree_mass(layers)
    }

    pub fn set_bush_mass(&mut self, layers: u32) -> u32 {
        self.renderer.set_bush_mass(layers)
    }

    pub fn set_vegetation_mass(&mut self, layers: u32) -> u32 {
        self.renderer.set_vegetation_mass(layers)
    }

    pub fn set_grass_density(&mut self, density: f32) {
        self.renderer.set_grass_density(density);
    }

    pub fn set_grass_distance(&mut self, distance: f32) {
        self.renderer.set_grass_distance(distance);
    }

    pub fn set_msaa_samples(&mut self, requested: u32) -> Result<u32, JsValue> {
        let actual = self.renderer.set_msaa_samples(requested);
        self.renderer.render()?;
        Ok(actual)
    }

    pub fn msaa_samples(&self) -> u32 {
        self.renderer.msaa_samples()
    }

    pub fn car_shadow_mode(&self) -> String {
        car_shadow_mode_name(self.renderer.car_shadow_mode()).to_string()
    }

    pub fn set_time_of_day(&mut self, hours: f32) -> f64 {
        self.renderer.set_time_of_day(hours)
    }

    pub fn time_of_day(&self) -> f32 {
        self.renderer.time_of_day()
    }

    pub fn baked_resolution(&self) -> u32 {
        self.renderer.baked_resolution()
    }

    pub fn last_bake_ms(&self) -> f64 {
        self.renderer.last_bake_ms()
    }

    pub fn set_camera(
        &mut self,
        eye_x: f32,
        eye_y: f32,
        eye_z: f32,
        target_x: f32,
        target_y: f32,
        target_z: f32,
    ) {
        self.camera.eye = [eye_x, eye_y, eye_z];
        self.camera.target = [target_x, target_y, target_z];
        self.renderer.set_camera(self.camera);
        self.renderer.set_grass_center_xz(eye_x, eye_z);
        self.renderer
            .set_shadow_focus([target_x, target_y, target_z], TRACK_SHADOW_EXTENT);
    }

    pub fn reset_camera(&mut self) {
        self.camera = self.initial_camera;
        self.renderer.set_camera(self.camera);
        self.renderer
            .set_grass_center_xz(self.camera.eye[0], self.camera.eye[2]);
        self.renderer
            .set_shadow_focus(self.camera.target, TRACK_SHADOW_EXTENT);
    }
}

struct GaragePack {
    physics: sim_types::CarPhysics,
    visual: sim_types::CarVisual,
    manifest: sim_types::AssetManifest,
}

fn parse_garage_pack(car_bytes: &[u8]) -> Result<GaragePack, JsValue> {
    let car_pack = sim_asset::Pack::from_bytes(car_bytes).map_err(js_error)?;
    if car_pack.kind() != sim_types::AssetKind::Car {
        return Err(JsValue::from_str("expected car packs"));
    }
    Ok(GaragePack {
        physics: car_pack.car_physics_owned().map_err(js_error)?,
        visual: car_pack.car_visual_owned().map_err(js_error)?,
        manifest: car_pack.manifest().clone(),
    })
}

fn scale_emissive(color: [f32; 3], scale: f32) -> [f32; 3] {
    [color[0] * scale, color[1] * scale, color[2] * scale]
}

#[wasm_bindgen]
pub struct GarageViewer {
    renderer: renderer::Renderer,
    debug_info: String,
    bays: Vec<GarageBay>,
    lamps: Vec<garage::ConcreteLamp>,
    flicker_start: Vec<Option<f64>>,
    base_spot_intensity: f32,
    selected_bay: usize,
    steer: f32,
    spin: f32,
    initial_camera: Camera,
    camera: Camera,
    car_shadow_range: Option<std::ops::Range<usize>>,
    layout: &'static str,
}

#[wasm_bindgen]
impl GarageViewer {
    pub async fn create_concrete(
        canvas: web_sys::HtmlCanvasElement,
        bay_ids: js_sys::Array,
        car_packs: js_sys::Array,
        paintable: js_sys::Array,
    ) -> Result<GarageViewer, JsValue> {
        let bay_count = bay_ids.length() as usize;
        if bay_count == 0 {
            return Err(JsValue::from_str("expected at least one bay id"));
        }
        let mut ids = Vec::with_capacity(bay_count);
        for value in bay_ids.iter() {
            let id = value
                .as_string()
                .ok_or_else(|| JsValue::from_str("bay id must be a string"))?;
            ids.push(id);
        }
        let mut paintable_flags = Vec::with_capacity(bay_count);
        for index in 0..bay_count {
            paintable_flags.push(paintable.get(index as u32).as_bool().unwrap_or(false));
        }
        let mut packs = Vec::with_capacity(bay_count);
        for index in 0..bay_count {
            let value = car_packs.get(index as u32);
            if value.is_null() || value.is_undefined() {
                packs.push(None);
            } else {
                let car_bytes = js_sys::Uint8Array::new(&value).to_vec();
                packs.push(Some(parse_garage_pack(&car_bytes)?));
            }
        }
        let cars = packs
            .iter()
            .map(|pack| {
                pack.as_ref().map(|pack| garage::GarageCar {
                    physics: &pack.physics,
                    visual: &pack.visual,
                    manifest: &pack.manifest,
                })
            })
            .collect::<Vec<_>>();

        let garage::ConcreteGarageBuild {
            mut scene,
            mut lights,
            lamps,
        } = garage::build_concrete_garage(&ids, &cars, 0, &paintable_flags)
            .map_err(|error| JsValue::from_str(&error))?;
        let base_spot_intensity = lights.first().map(|light| light.intensity).unwrap_or(0.0);
        for light in &mut lights {
            light.intensity = 0.0;
        }
        let bays = std::mem::take(&mut scene.garage_bays);
        let debug_info = scene.debug_info.clone();
        let camera = bays.first().map(|bay| bay.camera).unwrap_or(scene.camera);
        let shadow_focus = camera.target;
        let ground_y = bays
            .iter()
            .find(|bay| bay.loaded)
            .map(|bay| bay.decal_ground_y)
            .unwrap_or(0.0);
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for bay in &bays {
            let point = Vec3::from_array(bay.decal_center);
            min = min.min(point);
            max = max.max(point);
        }
        let center = if min.is_finite() && max.is_finite() {
            (min + max) * 0.5
        } else {
            Vec3::new(0.0, ground_y, 0.0)
        };
        let half_extent = ((max.x - min.x).max(max.z - min.z) * 0.5 + 20.0).clamp(60.0, 140.0);
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);
        let mut renderer =
            renderer::Renderer::new(canvas, width, height, scene, &GpuTuning::default()).await?;
        renderer.set_lines_visible(false);
        renderer.set_baked_region(center.to_array(), half_extent, ground_y);
        renderer.set_garage_lights(true, garage::CONCRETE_AMBIENT, &lights);
        renderer.set_shadow_focus(shadow_focus, GARAGE_SHADOW_EXTENT);
        for lamp in &lamps {
            renderer.set_mesh_emissive(lamp.housing_mesh, [0.0; 3]);
            renderer.set_mesh_emissive(lamp.lens_mesh, [0.0; 3]);
        }
        let flicker_start = vec![None; bays.len()];
        let mut viewer = GarageViewer {
            renderer,
            debug_info,
            bays,
            lamps,
            flicker_start,
            base_spot_intensity,
            selected_bay: 0,
            steer: 0.0,
            spin: 0.0,
            initial_camera: camera,
            camera,
            car_shadow_range: None,
            layout: "line",
        };
        viewer.update_decals();
        Ok(viewer)
    }

    /// Load a car pack into an existing empty bay. The bay camera and light do
    /// not move; only the car meshes, textures and decal are appended.
    pub fn load_bay(
        &mut self,
        index: usize,
        car_pack: js_sys::Uint8Array,
        paintable: bool,
    ) -> Result<String, JsValue> {
        let Some(existing) = self.bays.get(index) else {
            return Err(JsValue::from_str("bay index out of range"));
        };
        if existing.loaded {
            return Err(JsValue::from_str("bay is already loaded"));
        }
        let camera = existing.camera;
        let paint_index = existing.paint;
        let car_bytes = car_pack.to_vec();
        let pack = parse_garage_pack(&car_bytes)?;
        let car = garage::GarageCar {
            physics: &pack.physics,
            visual: &pack.visual,
            manifest: &pack.manifest,
        };
        let (scene, mut bay) = garage::build_concrete_car_scene(
            &car,
            index,
            self.bays.len(),
            paint_index,
            camera,
            paintable,
        )
        .map_err(|error| JsValue::from_str(&error))?;
        let mesh_offset = self.renderer.append_scene(&scene).start;
        bay.body_mesh_index += mesh_offset;
        for wheel in &mut bay.wheels {
            wheel.mesh_index += mesh_offset;
        }
        if let Some(decal) = bay.decal_mesh_index.as_mut() {
            *decal += mesh_offset;
        }
        if let Some(slot) = self.bays.get_mut(index) {
            *slot = bay;
        }
        if let Some(start) = self.flicker_start.get_mut(index) {
            *start = None;
        }
        self.update_decals();
        self.refresh_debug_info();
        Ok(self.bay_info())
    }

    fn refresh_debug_info(&mut self) {
        let Some(bay) = self.bays.iter().find(|bay| bay.loaded) else {
            return;
        };
        let cars = self
            .bays
            .iter()
            .filter(|bay| bay.loaded)
            .map(|bay| {
                serde_json::json!({
                    "id": bay.car_id,
                    "meshCount": bay.car.get("meshCount").cloned().unwrap_or(serde_json::Value::Null),
                })
            })
            .collect::<Vec<_>>();
        let mut value: serde_json::Value =
            serde_json::from_str(&self.debug_info).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(object) = value.as_object_mut() {
            object.insert("car".to_string(), bay.car.clone());
            object.insert("cars".to_string(), serde_json::Value::Array(cars));
        }
        self.debug_info = value.to_string();
    }

    fn update_decals(&mut self) {
        let light = Vec3::from_array(self.renderer.sun_direction());
        for bay in &self.bays {
            let Some(index) = bay.decal_mesh_index else {
                continue;
            };
            let height = (bay.decal_ground_y - bay.decal_center[1]).abs() + 0.7;
            self.renderer.set_shadow_decal(
                index,
                bay.decal_center,
                [0.0, 1.0, 0.0],
                bay.decal_yaw,
                bay.decal_width,
                bay.decal_length,
                light.to_array(),
                height,
            );
        }
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        self.renderer.resize(width, height);
    }

    pub fn set_wheel_angles(&mut self, steer: f32, spin: f32) {
        self.steer = steer;
        self.spin = spin;
        self.apply_wheel_angles();
    }

    fn apply_wheel_angles(&mut self) {
        let Some(bay) = self.bays.get(self.selected_bay) else {
            return;
        };
        for wheel in &bay.wheels {
            let spin_rotation = glam::Mat4::from_rotation_x(-self.spin);
            let rotation = if wheel.is_front {
                glam::Mat4::from_rotation_y(self.steer) * spin_rotation
            } else {
                spin_rotation
            };
            self.renderer
                .set_mesh_model(wheel.mesh_index, wheel.base_model * rotation);
        }
    }

    pub fn select_bay(&mut self, index: usize) -> String {
        if self.bays.is_empty() {
            return self.camera_info();
        }
        self.selected_bay = index % self.bays.len();
        let camera = self.bays[self.selected_bay].camera;
        self.initial_camera = camera;
        self.renderer
            .set_shadow_focus(camera.target, GARAGE_SHADOW_EXTENT);
        self.apply_wheel_angles();
        camera_json(&camera)
    }

    pub fn bay_info(&self) -> String {
        let bay = self.bays.get(self.selected_bay);
        serde_json::json!({
            "selected": self.selected_bay,
            "count": self.bays.len(),
            "layout": self.layout,
            "loaded": bay.map(|bay| bay.loaded).unwrap_or(false),
            "name": bay.map(|bay| bay.name.clone()).unwrap_or_default(),
            "carId": bay.map(|bay| bay.car_id.clone()).unwrap_or_default(),
            "car": bay.map(|bay| bay.car.clone()).unwrap_or(serde_json::Value::Null),
            "color": bay.map(|bay| bay.color),
            "colorName": bay.map(|bay| bay.color_name).unwrap_or_default(),
            "paint": bay.map(|bay| bay.paint),
            "paintName": bay.map(bay_paint_name).unwrap_or_default(),
            "recolorable": bay.map(|bay| bay.recolorable).unwrap_or(false),
        })
        .to_string()
    }

    pub fn bay_list(&self) -> String {
        serde_json::to_string(
            &self
                .bays
                .iter()
                .enumerate()
                .map(|(index, bay)| {
                    serde_json::json!({
                        "index": index,
                        "loaded": bay.loaded,
                        "name": bay.name,
                        "carId": bay.car_id,
                        "color": bay.color,
                        "colorName": bay.color_name,
                        "paint": bay.paint,
                        "paintName": bay_paint_name(bay),
                        "recolorable": bay.recolorable,
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".to_string())
    }

    pub fn paint_options(&self, bay: usize) -> String {
        let palette = self
            .bays
            .get(bay)
            .map(|bay| palette_for(&bay.car_id))
            .unwrap_or(FALLBACK_PALETTE);
        paint_options_json(palette)
    }

    pub fn set_bay_paint(&mut self, bay: usize, paint: usize) -> String {
        let palette = self
            .bays
            .get(bay)
            .map(|bay| palette_for(&bay.car_id))
            .unwrap_or(FALLBACK_PALETTE);
        let paint = paint % palette.len();
        let entry = palette[paint];
        if let Some(bay_state) = self.bays.get_mut(bay) {
            if bay_state.recolorable {
                bay_state.paint = paint;
                bay_state.color = entry.color;
                bay_state.color_name = entry.name;
                if let Some(vertices) = garage::recolored_body_vertices(bay_state, paint) {
                    self.renderer
                        .set_mesh_vertex_colors(bay_state.body_mesh_index, &vertices);
                }
                if let Some(texture) = garage::recolored_body_texture(bay_state, paint) {
                    self.renderer
                        .set_mesh_texture(bay_state.body_mesh_index, &texture);
                }
            }
        }
        self.bay_info()
    }

    pub fn set_selected_paint(&mut self, paint: usize) -> String {
        let selected = self.selected_bay;
        self.set_bay_paint(selected, paint)
    }

    fn update_garage_lights(&mut self) {
        let now = performance_now();
        for index in 0..self.bays.len() {
            let scale = if self.bays[index].loaded {
                let start = match self.flicker_start[index] {
                    Some(start) => start,
                    None => {
                        let start = now + index as f64 * 0.03;
                        self.flicker_start[index] = Some(start);
                        start
                    }
                };
                garage::concrete_lamp_flicker((now - start) as f32, index)
            } else {
                0.0
            };
            self.renderer
                .set_garage_light_intensity(index, self.base_spot_intensity * scale);
            if let Some(lamp) = self.lamps.get(index) {
                self.renderer.set_mesh_emissive(
                    lamp.housing_mesh,
                    scale_emissive(garage::CONCRETE_LAMP_HOUSING_EMISSIVE, scale),
                );
                self.renderer.set_mesh_emissive(
                    lamp.lens_mesh,
                    scale_emissive(garage::CONCRETE_LAMP_LENS_EMISSIVE, scale),
                );
            }
        }
    }

    pub fn render(&mut self) -> Result<(), JsValue> {
        self.update_garage_lights();
        self.renderer.render()
    }

    pub fn debug_info(&self) -> String {
        self.debug_info.clone()
    }

    pub fn camera_info(&self) -> String {
        camera_json(&self.camera)
    }

    pub fn set_environment_shadow_mode(&mut self, mode: &str) {
        self.renderer
            .set_environment_shadow_mode(environment_shadow_mode(mode));
    }

    pub fn environment_shadow_mode(&self) -> String {
        environment_shadow_mode_name(self.renderer.environment_shadow_mode()).to_string()
    }

    pub fn set_car_shadow_mode(&mut self, mode: &str) {
        let mode = car_shadow_mode(mode);
        self.renderer.set_car_shadow_mode(mode, false);
        if let Some(range) = self.car_shadow_range.clone() {
            self.renderer
                .set_static_shadow_range(range, mode != CarShadowMode::Off);
        }
        self.update_decals();
    }

    pub fn set_debug_lines_visible(&mut self, visible: bool) {
        self.renderer.set_lines_visible(visible);
    }

    pub fn set_grass_texture_enabled(&mut self, enabled: bool) {
        self.renderer.set_grass_texture_enabled(enabled);
    }

    pub fn set_grass_shader_enabled(&mut self, enabled: bool) {
        self.renderer.set_grass_shader_enabled(enabled);
    }

    pub fn set_grass_distance(&mut self, distance: f32) {
        self.renderer.set_grass_distance(distance);
    }

    pub fn set_terrain_tuning(&mut self, variety: f32, paint_mix: f32) {
        self.renderer
            .set_terrain_tuning(&TerrainTuning { variety, paint_mix });
    }

    pub fn set_sky_tuning(&mut self, cloud_cover: f32, softness: f32) {
        self.renderer.set_sky_tuning(&SkyTuning {
            cloud_cover,
            softness,
        });
    }

    pub fn set_msaa_samples(&mut self, requested: u32) -> Result<u32, JsValue> {
        let actual = self.renderer.set_msaa_samples(requested);
        self.renderer.render()?;
        Ok(actual)
    }

    pub fn msaa_samples(&self) -> u32 {
        self.renderer.msaa_samples()
    }

    pub fn car_shadow_mode(&self) -> String {
        car_shadow_mode_name(self.renderer.car_shadow_mode()).to_string()
    }

    pub fn set_time_of_day(&mut self, hours: f32) -> f64 {
        let bake_ms = self.renderer.set_time_of_day(hours);
        self.update_decals();
        bake_ms
    }

    pub fn time_of_day(&self) -> f32 {
        self.renderer.time_of_day()
    }

    pub fn baked_resolution(&self) -> u32 {
        self.renderer.baked_resolution()
    }

    pub fn last_bake_ms(&self) -> f64 {
        self.renderer.last_bake_ms()
    }

    pub fn set_camera(
        &mut self,
        eye_x: f32,
        eye_y: f32,
        eye_z: f32,
        target_x: f32,
        target_y: f32,
        target_z: f32,
    ) {
        self.camera.eye = [eye_x, eye_y, eye_z];
        self.camera.target = [target_x, target_y, target_z];
        self.renderer.set_camera(self.camera);
        self.renderer
            .set_shadow_focus([target_x, target_y, target_z], GARAGE_SHADOW_EXTENT);
    }

    pub fn reset_camera(&mut self) {
        self.camera = self.initial_camera;
        self.renderer.set_camera(self.camera);
        self.renderer
            .set_shadow_focus(self.camera.target, GARAGE_SHADOW_EXTENT);
    }

    pub fn steer_angle(&self) -> f32 {
        self.steer
    }

    pub fn spin_angle(&self) -> f32 {
        self.spin
    }
}

fn state_from_frame(frame: &[f32]) -> Result<VehicleState, JsValue> {
    if frame.len() < SNAPSHOT_STATE_FLOATS {
        return Err(JsValue::from_str("remote snapshot is too short"));
    }
    let position = Vec3::new(
        frame[snapshot::POSITION],
        frame[snapshot::POSITION + 1],
        frame[snapshot::POSITION + 2],
    );
    let rotation = Quat::from_xyzw(
        frame[snapshot::ROTATION],
        frame[snapshot::ROTATION + 1],
        frame[snapshot::ROTATION + 2],
        frame[snapshot::ROTATION + 3],
    );
    let rotation = if rotation.length_squared() > 1e-8 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    };
    let contact_center = Vec3::new(
        frame[snapshot::CONTACT_CENTER],
        frame[snapshot::CONTACT_CENTER + 1],
        frame[snapshot::CONTACT_CENTER + 2],
    );
    let contact_normal = Vec3::new(
        frame[snapshot::CONTACT_NORMAL],
        frame[snapshot::CONTACT_NORMAL + 1],
        frame[snapshot::CONTACT_NORMAL + 2],
    )
    .normalize_or(Vec3::Y);
    let mut wheels = [WheelState::default(); 4];
    let surface_ids = frame[snapshot::SURFACE_IDS].max(0.0) as u32;
    for (index, wheel) in wheels.iter_mut().enumerate() {
        wheel.surface_id = ((surface_ids >> (index * 6)) & 0x3f) as u16;
        wheel.angular_velocity = frame[snapshot::WHEEL_ANGULAR_SPEEDS + index];
        wheel.suspension_compression = frame[snapshot::SUSPENSION_TRAVEL + index];
        wheel.slip_ratio = frame[snapshot::SLIP_RATIO + index];
        wheel.slip_angle = frame[snapshot::SLIP_ANGLE + index];
        wheel.normal_load = frame[snapshot::TIRE_LOAD + index];
        wheel.contact = frame[snapshot::CONTACT_FLAGS + index] > 0.5;
        wheel.surface_friction = frame[snapshot::SURFACE_FRICTION + index];
        wheel.steer_angle = frame[snapshot::WHEEL_STEER_ANGLE + index];
        wheel.spin_angle = frame[snapshot::WHEEL_SPIN_ANGLE + index];
        wheel.contact_point = contact_center;
        wheel.contact_normal = contact_normal;
    }
    Ok(VehicleState {
        position,
        rotation,
        velocity: Vec3::new(
            frame[snapshot::VELOCITY],
            frame[snapshot::VELOCITY + 1],
            frame[snapshot::VELOCITY + 2],
        ),
        angular_velocity: Vec3::new(
            frame[snapshot::ANGULAR_VELOCITY],
            frame[snapshot::ANGULAR_VELOCITY + 1],
            frame[snapshot::ANGULAR_VELOCITY + 2],
        ),
        wheels,
        engine_rpm: frame[snapshot::ENGINE_RPM],
        gear: frame[snapshot::GEAR].round() as i32,
        steering_rack_torque: frame[snapshot::RACK_TORQUE],
        tick: frame[snapshot::TICK].max(0.0) as u64,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParticleQuality {
    High,
    Low,
    Off,
}

impl ParticleQuality {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "high" => Some(Self::High),
            "low" => Some(Self::Low),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

fn local_particles_tuning(base: &ParticleTuning, quality: ParticleQuality) -> ParticleTuning {
    let mut tuning = base.clone();
    match quality {
        ParticleQuality::High => {}
        ParticleQuality::Low => {
            tuning.max_active = tuning.max_active.min(120);
            tuning.max_spawn_per_step = tuning.max_spawn_per_step.min(2);
        }
        ParticleQuality::Off => {
            tuning.max_active = 0;
            tuning.max_spawn_per_step = 0;
        }
    }
    tuning
}

fn remote_particles_tuning(base: &ParticleTuning, quality: ParticleQuality) -> ParticleTuning {
    let mut tuning = base.clone();
    let (max_active, max_spawn_per_step) = match quality {
        ParticleQuality::High => (160, 4),
        ParticleQuality::Low => (60, 2),
        ParticleQuality::Off => (0, 0),
    };
    tuning.max_active = tuning.max_active.min(max_active);
    tuning.max_spawn_per_step = tuning.max_spawn_per_step.min(max_spawn_per_step);
    tuning
}

/// Lowest contact speed that produces a visible effect.
const CONTACT_MIN_SPEED: f32 = 0.5;
/// Finite contact coordinates are clamped to this world-space magnitude.
const CONTACT_MAX_COORD: f32 = 10_000.0;

/// Clamp a contact sample and select a bounded particle budget.
///
/// Returns `None` for non-finite input, speeds below the visible threshold, or
/// when Tyre effects are off. The returned budget never exceeds the per-quality
/// cap or [`crate::particles::CONTACT_MAX_PARTICLES`].
fn contact_effect_sample(
    x: f32,
    y: f32,
    z: f32,
    speed: f32,
    quality: ParticleQuality,
) -> Option<(Vec3, usize)> {
    if !x.is_finite() || !y.is_finite() || !z.is_finite() || !speed.is_finite() {
        return None;
    }
    let max_budget = match quality {
        ParticleQuality::Off => return None,
        ParticleQuality::Low => 5,
        ParticleQuality::High => 14,
    };
    let speed = speed.clamp(0.0, crate::particles::CONTACT_MAX_SPEED);
    if speed < CONTACT_MIN_SPEED {
        return None;
    }
    let fraction = (speed / crate::particles::CONTACT_MAX_SPEED).sqrt();
    let budget = ((fraction * max_budget as f32).ceil() as usize)
        .clamp(1, max_budget)
        .min(crate::particles::CONTACT_MAX_PARTICLES);
    let point = Vec3::new(
        x.clamp(-CONTACT_MAX_COORD, CONTACT_MAX_COORD),
        y.clamp(-CONTACT_MAX_COORD, CONTACT_MAX_COORD),
        z.clamp(-CONTACT_MAX_COORD, CONTACT_MAX_COORD),
    );
    Some((point, budget))
}

/// Interior meshes (dashboard, gauges, steering wheel) are only shown in the
/// cockpit/interior camera; exterior shots hide them.
fn cockpit_interior_visible(mode: CameraMode) -> bool {
    mode == CameraMode::Cockpit
}

/// Far plane for Drive projections; near planes vary by camera mode so distant
/// (isometric) glass keeps enough depth precision.
const DRIVE_DEPTH_FAR: f32 = 5000.0;

/// Mode-specific near plane for the Drive camera. Isometric sits ~31 m out and
/// benefits from a 2 m near plane; close cockpit/bonnet shots keep 0.1 m.
fn camera_depth_near(mode: CameraMode) -> f32 {
    match mode {
        CameraMode::Isometric => 2.0,
        CameraMode::Chase | CameraMode::Orbit => 0.25,
        _ => 0.1,
    }
}

/// Steering wheel rotation per unit of road-wheel steer angle (~720-850°
/// lock-to-lock at a typical max steer angle).
const STEERING_WHEEL_RATIO: f32 = 12.0;

/// Local-Z steering spin before the car-local placement transform.
///
/// Positive `steer_angle` is a left turn (front wheels rotate + about Y), so
/// the wheel turns counter-clockwise as seen by the driver: a positive +Z spin
/// in model space moves the top of the wheel to the left.
fn steering_wheel_model(car_world: Mat4, rig: &CarRig, steer_angle: f32) -> Option<(usize, Mat4)> {
    rig.steering_mesh_index.map(|index| {
        let model = car_world
            * rig.steering_local
            * Mat4::from_rotation_z(steer_angle * STEERING_WHEEL_RATIO);
        (index, model)
    })
}

fn set_rig_cockpit_visible(renderer: &mut impl MeshSink, rig: &CarRig, visible: bool) {
    if let Some(index) = rig.dashboard_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    if let Some(index) = rig.speedometer_face_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    if let Some(index) = rig.rpm_face_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    for needle in &rig.cockpit_needles {
        renderer.set_mesh_visible(needle.mesh_index, visible);
    }
    for cover in &rig.cockpit_covers {
        renderer.set_mesh_visible(cover.mesh_index, visible);
    }
    for segment in &rig.gear_segments {
        renderer.set_mesh_visible(segment.mesh_index, visible);
    }
    if let Some(index) = rig.steering_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    for index in &rig.cabin_meshes {
        renderer.set_mesh_visible(*index, visible);
    }
}

fn set_rig_exterior_visible(renderer: &mut impl MeshSink, rig: &CarRig, visible: bool) {
    renderer.set_mesh_visible(rig.body_mesh_index, visible);
    for index in &rig.extra_body_meshes {
        renderer.set_mesh_visible(*index, visible);
    }
    for index in &rig.cabin_meshes {
        renderer.set_mesh_visible(*index, false);
    }
    if let Some(index) = rig.glass_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    if let Some(index) = rig.brake_light_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    if let Some(index) = rig.reverse_light_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    for wheel in &rig.wheels {
        renderer.set_mesh_visible(wheel.mesh_index, visible);
    }
    if let Some(index) = rig.decal_mesh_index {
        renderer.set_mesh_visible(index, visible);
    }
    if !visible {
        if let Some(index) = rig.dashboard_mesh_index {
            renderer.set_mesh_visible(index, false);
        }
        if let Some(index) = rig.speedometer_face_mesh_index {
            renderer.set_mesh_visible(index, false);
        }
        if let Some(index) = rig.rpm_face_mesh_index {
            renderer.set_mesh_visible(index, false);
        }
        for needle in &rig.cockpit_needles {
            renderer.set_mesh_visible(needle.mesh_index, false);
        }
        for cover in &rig.cockpit_covers {
            renderer.set_mesh_visible(cover.mesh_index, false);
        }
        for segment in &rig.gear_segments {
            renderer.set_mesh_visible(segment.mesh_index, false);
        }
        if let Some(index) = rig.steering_mesh_index {
            renderer.set_mesh_visible(index, false);
        }
    }
}

/// Stale remote stream indicator: draw the remote car translucent and without
/// shadows. It stays where it was last rendered so the local driver can still
/// see where the opponent was, but it no longer reads as a solid car.
const REMOTE_GHOST_ALPHA: f32 = 0.32;

fn set_rig_ghost(renderer: &mut impl MeshSink, rig: &CarRig, ghost: bool) {
    let alpha = if ghost { REMOTE_GHOST_ALPHA } else { 1.0 };
    renderer.set_mesh_alpha(rig.body_mesh_index, alpha);
    for index in &rig.extra_body_meshes {
        renderer.set_mesh_alpha(*index, alpha);
    }
    for index in &rig.cabin_meshes {
        renderer.set_mesh_alpha(*index, alpha);
    }
    if let Some(index) = rig.glass_mesh_index {
        renderer.set_mesh_alpha(index, alpha);
    }
    if let Some(index) = rig.brake_light_mesh_index {
        renderer.set_mesh_alpha(index, alpha);
    }
    if let Some(index) = rig.reverse_light_mesh_index {
        renderer.set_mesh_alpha(index, alpha);
    }
    for wheel in &rig.wheels {
        renderer.set_mesh_alpha(wheel.mesh_index, alpha);
    }
    if let Some(index) = rig.decal_mesh_index {
        renderer.set_mesh_alpha(index, alpha);
    }
}

/// Place rigid wheel models using their authored car-local transforms.
fn set_rig_wheel_models(
    renderer: &mut impl MeshSink,
    rig: &CarRig,
    car_world: Mat4,
    state: &VehicleState,
) {
    for (index, wheel) in rig.wheels.iter().enumerate() {
        let wheel_state = state.wheels.get(index).copied().unwrap_or_default();
        let spin = Mat4::from_rotation_x(-wheel_state.spin_angle);
        let rotation = if wheel.is_front {
            Mat4::from_rotation_y(wheel_state.steer_angle) * spin
        } else {
            spin
        };
        renderer.set_mesh_model(wheel.mesh_index, car_world * wheel.local_model * rotation);
    }
}

/// Move the car body and all body-group meshes (including `body_cabin`) with
/// the car.
fn set_rig_body_model(renderer: &mut impl MeshSink, rig: &CarRig, car_world: Mat4) {
    let model = car_world * rig.body_local;
    renderer.set_mesh_model(rig.body_mesh_index, model);
    for index in &rig.extra_body_meshes {
        renderer.set_mesh_model(*index, model);
    }
    for index in &rig.cabin_meshes {
        renderer.set_mesh_model(*index, model);
    }
}

fn update_remote_rig(
    renderer: &mut impl MeshSink,
    rig: &CarRig,
    state: &VehicleState,
    brake: f32,
    _cockpit: bool,
) {
    let car_world = Mat4::from_rotation_translation(state.rotation, state.position);
    set_rig_body_model(renderer, rig, car_world);
    if let Some(index) = rig.glass_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.body_local);
    }
    if let Some(index) = rig.brake_light_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.body_local);
        renderer.set_mesh_emissive(
            index,
            if brake > 0.05 {
                [5.0, 0.12, 0.02]
            } else {
                [0.0; 3]
            },
        );
    }
    if let Some(index) = rig.reverse_light_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.body_local);
        renderer.set_mesh_emissive(
            index,
            if state.gear == -1 {
                [3.5, 3.5, 3.5]
            } else {
                [0.0; 3]
            },
        );
    }
    set_rig_wheel_models(renderer, rig, car_world, state);
    if let Some(index) = rig.decal_mesh_index {
        let mut contact_count = 0.0f32;
        let mut contact = Vec3::ZERO;
        let mut normal = Vec3::ZERO;
        for wheel in &state.wheels {
            if wheel.contact {
                contact += wheel.contact_point;
                normal += wheel.contact_normal;
                contact_count += 1.0;
            }
        }
        let base = if contact_count > 0.0 {
            contact / contact_count
        } else {
            state.position
        };
        let normal = if normal.length_squared() > 0.001 {
            normal.normalize()
        } else {
            Vec3::Y
        };
        let light = Vec3::from_array(renderer.sun_direction());
        let yaw = shadow_decal_yaw(state.rotation * Vec3::NEG_Z);
        renderer.set_shadow_decal(
            index,
            base.to_array(),
            normal.to_array(),
            yaw,
            rig.decal_width,
            rig.decal_length,
            light.to_array(),
            0.7,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn update_style_car_rig(
    renderer: &mut impl MeshSink,
    rig: &CarRig,
    position: Vec3,
    rotation: Quat,
    state: &VehicleState,
    brake: f32,
    cockpit: bool,
) {
    let car_world = Mat4::from_rotation_translation(rotation, position);
    set_rig_body_model(renderer, rig, car_world);
    if let Some(index) = rig.glass_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.body_local);
    }
    if let Some(index) = rig.dashboard_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.dashboard_local);
    }
    if let Some(index) = rig.speedometer_face_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.dashboard_local);
    }
    if let Some(index) = rig.rpm_face_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.dashboard_local);
    }
    for cover in &rig.cockpit_covers {
        renderer.set_mesh_model(cover.mesh_index, car_world * rig.dashboard_local);
    }
    let speed_kph = state.velocity.length() * 3.6;
    let gear_fraction = ((state.gear.max(1) - 1) as f32 / 5.0).clamp(0.0, 1.0);
    for needle in &rig.cockpit_needles {
        let fraction = match needle.source {
            CockpitNeedleSource::Speed => (speed_kph / 330.0).clamp(0.0, 1.0),
            CockpitNeedleSource::Rpm => (state.engine_rpm / 10_000.0).clamp(0.0, 1.0),
            CockpitNeedleSource::Gear => gear_fraction,
        };
        let angle = 135.0_f32.to_radians() - fraction * 270.0_f32.to_radians();
        let model = car_world
            * rig.dashboard_local
            * Mat4::from_translation(needle.center)
            * Mat4::from_rotation_z(angle);
        renderer.set_mesh_model(needle.mesh_index, model);
    }
    for segment in &rig.gear_segments {
        let model = car_world * rig.dashboard_local * Mat4::from_translation(segment.center);
        renderer.set_mesh_model(segment.mesh_index, model);
        renderer.set_mesh_visible(segment.mesh_index, cockpit && state.gear == segment.gear);
    }
    if let Some(index) = rig.brake_light_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.body_local);
        renderer.set_mesh_emissive(
            index,
            if brake > 0.05 {
                [5.0, 0.12, 0.02]
            } else {
                [0.0; 3]
            },
        );
    }
    if let Some(index) = rig.reverse_light_mesh_index {
        renderer.set_mesh_model(index, car_world * rig.body_local);
        renderer.set_mesh_emissive(
            index,
            if state.gear == -1 {
                [4.0, 4.0, 4.0]
            } else {
                [0.0; 3]
            },
        );
    }
    set_rig_wheel_models(renderer, rig, car_world, state);
    let steer = state
        .wheels
        .first()
        .map(|wheel| wheel.steer_angle)
        .unwrap_or(0.0);
    if let Some((index, model)) = steering_wheel_model(car_world, rig, steer) {
        renderer.set_mesh_model(index, model);
    }
}

fn auto_gear(speed_mps: f32) -> i32 {
    let kph = speed_mps * 3.6;
    if kph < 25.0 {
        1
    } else if kph < 50.0 {
        2
    } else if kph < 80.0 {
        3
    } else if kph < 115.0 {
        4
    } else if kph < 160.0 {
        5
    } else {
        6
    }
}

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

fn merge_json(target: &mut serde_json::Value, patch: serde_json::Value) {
    match (target, patch) {
        (serde_json::Value::Object(target), serde_json::Value::Object(patch)) => {
            for (key, value) in patch {
                match target.get_mut(&key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        target.insert(key, value);
                    }
                }
            }
        }
        (target, patch) => *target = patch,
    }
}

/// Collision debug wireframe vertical extent in vehicle-local metres.
const COLLISION_DEBUG_BOTTOM: f32 = 0.1;
const COLLISION_DEBUG_TOP: f32 = 1.2;
const COLLISION_DEBUG_COLOR: [f32; 3] = [0.15, 1.0, 0.35];
const COLLISION_DEBUG_EDGES: usize = 12;

/// Semi-transparent collision-box fill overlay colour and opacity.
const COLLISION_FILL_MESH_NAME: &str = "collision_debug_fill";
const COLLISION_FILL_ALPHA: f32 = 0.22;

fn collision_fill_alpha() -> f32 {
    COLLISION_FILL_ALPHA.clamp(0.0, 1.0)
}

/// Default collision overlay state: both the wireframe and fill are off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CollisionOverlayFlags {
    wireframe: bool,
    fill: bool,
}

/// Car-local transform that places the unit fill cube over the planar
/// collision box. The unit cube spans [-0.5, 0.5] on each axis.
fn collision_fill_model(state: &VehicleState, collision: CollisionBox) -> Mat4 {
    let box_center = Vec3::new(
        collision.center_x,
        (COLLISION_DEBUG_BOTTOM + COLLISION_DEBUG_TOP) * 0.5,
        collision.center_z,
    );
    let box_size = Vec3::new(
        collision.half_width * 2.0,
        COLLISION_DEBUG_TOP - COLLISION_DEBUG_BOTTOM,
        collision.half_length * 2.0,
    );
    Mat4::from_rotation_translation(state.rotation, state.position)
        * Mat4::from_translation(box_center)
        * Mat4::from_scale(box_size)
}

fn update_collision_fill_overlay(
    renderer: &mut impl MeshSink,
    mesh_index: Option<usize>,
    enabled: bool,
    state: &VehicleState,
    collision: CollisionBox,
) {
    let Some(index) = mesh_index else {
        return;
    };
    renderer.set_mesh_visible(index, enabled);
    if enabled {
        renderer.set_mesh_model(index, collision_fill_model(state, collision));
    }
}

fn append_collision_fill_mesh(scene: &mut Scene) -> usize {
    let index = scene.meshes.len();
    scene.meshes.push(collision_fill_mesh());
    index
}

fn collision_fill_mesh() -> MeshData {
    let color = COLLISION_DEBUG_COLOR;
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [1.0, 0.0, 0.0],
            [
                [0.5, -0.5, -0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [0.5, 0.5, -0.5],
            ],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-0.5, -0.5, 0.5],
                [-0.5, -0.5, -0.5],
                [-0.5, 0.5, -0.5],
                [-0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [-0.5, 0.5, -0.5],
                [0.5, 0.5, -0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
            ],
        ),
        (
            [0.0, 0.0, 1.0],
            [
                [0.5, -0.5, 0.5],
                [-0.5, -0.5, 0.5],
                [-0.5, 0.5, 0.5],
                [0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [-0.5, -0.5, -0.5],
                [0.5, -0.5, -0.5],
                [0.5, 0.5, -0.5],
                [-0.5, 0.5, -0.5],
            ],
        ),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (normal, corners) in faces {
        let base = vertices.len() as u32;
        for position in corners {
            vertices.push(MeshVertex {
                position,
                normal,
                color,
                uv: [0.0, 0.0],
                wind: [0.0, 0.0],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData {
        name: COLLISION_FILL_MESH_NAME.to_string(),
        vertices,
        indices,
        model: Mat4::IDENTITY,
        texture: None,
        grass_texture: None,
        outline: None,
        alpha: collision_fill_alpha(),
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

/// Appends the 12 edges of one car's planar collision box as world-space lines.
fn append_collision_debug_box(
    lines: &mut Vec<LineVertex>,
    state: &VehicleState,
    collision: CollisionBox,
) {
    let corner = |x: f32, y: f32, z: f32| -> [f32; 3] {
        (state.position + state.rotation * Vec3::new(x, y, z)).to_array()
    };
    let cx = collision.center_x;
    let cz = collision.center_z;
    let hw = collision.half_width;
    let hl = collision.half_length;
    let bottom = [
        corner(cx - hw, COLLISION_DEBUG_BOTTOM, cz - hl),
        corner(cx + hw, COLLISION_DEBUG_BOTTOM, cz - hl),
        corner(cx + hw, COLLISION_DEBUG_BOTTOM, cz + hl),
        corner(cx - hw, COLLISION_DEBUG_BOTTOM, cz + hl),
    ];
    let top = [
        corner(cx - hw, COLLISION_DEBUG_TOP, cz - hl),
        corner(cx + hw, COLLISION_DEBUG_TOP, cz - hl),
        corner(cx + hw, COLLISION_DEBUG_TOP, cz + hl),
        corner(cx - hw, COLLISION_DEBUG_TOP, cz + hl),
    ];
    let edges = [
        (bottom[0], bottom[1]),
        (bottom[1], bottom[2]),
        (bottom[2], bottom[3]),
        (bottom[3], bottom[0]),
        (top[0], top[1]),
        (top[1], top[2]),
        (top[2], top[3]),
        (top[3], top[0]),
        (bottom[0], top[0]),
        (bottom[1], top[1]),
        (bottom[2], top[2]),
        (bottom[3], top[3]),
    ];
    debug_assert_eq!(edges.len(), COLLISION_DEBUG_EDGES);
    for (from, to) in edges {
        lines.push(LineVertex {
            position: from,
            color: COLLISION_DEBUG_COLOR,
        });
        lines.push(LineVertex {
            position: to,
            color: COLLISION_DEBUG_COLOR,
        });
    }
}

fn track_region(
    collision: &sim_types::TrackCollision,
    metadata: &sim_types::TrackMetadata,
) -> ([f32; 3], f32) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for (triangle, surface_id) in collision.surface_ids.iter().enumerate() {
        let grass = metadata
            .surfaces
            .get(*surface_id as usize)
            .is_some_and(|surface| surface.name.to_ascii_uppercase().contains("GRASS"));
        if grass {
            continue;
        }
        let start = triangle * 3;
        let Some(indices) = collision.indices.get(start..start + 3) else {
            break;
        };
        for index in indices {
            let Some(vertex) = collision.vertices.get(*index as usize) else {
                continue;
            };
            let point = Vec3::from_array(*vertex);
            min = min.min(point);
            max = max.max(point);
            any = true;
        }
    }
    if !any || !min.is_finite() || !max.is_finite() {
        for vertex in &collision.vertices {
            let point = Vec3::from_array(*vertex);
            min = min.min(point);
            max = max.max(point);
        }
    }
    if !min.is_finite() || !max.is_finite() {
        return ([0.0, 0.0, 0.0], 80.0);
    }
    let center = (min + max) * 0.5;
    let span = max - min;
    let half = (span.x.max(span.z) * 0.5 + 20.0).max(60.0);
    ([center.x, center.y, center.z], half)
}

pub(crate) fn shadow_decal_yaw(forward: Vec3) -> f32 {
    (-forward.x).atan2(-forward.z)
}

fn environment_shadow_mode(mode: &str) -> EnvironmentShadowMode {
    if mode.eq_ignore_ascii_case("hybrid") {
        EnvironmentShadowMode::Hybrid
    } else if mode.eq_ignore_ascii_case("baked") {
        EnvironmentShadowMode::Baked
    } else if mode.eq_ignore_ascii_case("off") {
        EnvironmentShadowMode::Off
    } else {
        EnvironmentShadowMode::High
    }
}

fn environment_shadow_mode_name(mode: EnvironmentShadowMode) -> &'static str {
    match mode {
        EnvironmentShadowMode::High => "high",
        EnvironmentShadowMode::Hybrid => "hybrid",
        EnvironmentShadowMode::Baked => "baked",
        EnvironmentShadowMode::Off => "off",
    }
}

fn car_shadow_mode(mode: &str) -> CarShadowMode {
    if mode.eq_ignore_ascii_case("silhouette") {
        CarShadowMode::Silhouette
    } else if mode.eq_ignore_ascii_case("off") {
        CarShadowMode::Off
    } else {
        CarShadowMode::Dynamic
    }
}

fn car_shadow_mode_name(mode: CarShadowMode) -> &'static str {
    match mode {
        CarShadowMode::Dynamic => "dynamic",
        CarShadowMode::Silhouette => "silhouette",
        CarShadowMode::Off => "off",
    }
}

fn camera_json(camera: &Camera) -> String {
    serde_json::json!({
        "eye": camera.eye,
        "target": camera.target,
        "fovY": camera.fov_y,
    })
    .to_string()
}

fn paint_options_json(palette: &[crate::paint::PaintColor]) -> String {
    serde_json::to_string(
        &palette
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                serde_json::json!({
                    "index": index,
                    "name": entry.name,
                    "color": entry.color,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_string())
}

fn bay_paint_name(bay: &GarageBay) -> &'static str {
    if bay.recolorable {
        let palette = palette_for(&bay.car_id);
        palette[bay.paint % palette.len()].name
    } else {
        "Factory livery"
    }
}

const GARAGE_SHADOW_EXTENT: f32 = 80.0;
const TRACK_SHADOW_EXTENT: f32 = 120.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CameraMode {
    Chase,
    Bonnet,
    Cockpit,
    Isometric,
    Orbit,
}

impl CameraMode {
    fn parse(mode: &str) -> Self {
        if mode.eq_ignore_ascii_case("bonnet") {
            CameraMode::Bonnet
        } else if mode.eq_ignore_ascii_case("cockpit") {
            CameraMode::Cockpit
        } else if mode.eq_ignore_ascii_case("isometric") || mode.eq_ignore_ascii_case("top") {
            CameraMode::Isometric
        } else if mode.eq_ignore_ascii_case("orbit") {
            CameraMode::Orbit
        } else {
            CameraMode::Chase
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            CameraMode::Chase => "chase",
            CameraMode::Bonnet => "bonnet",
            CameraMode::Cockpit => "cockpit",
            CameraMode::Isometric => "isometric",
            CameraMode::Orbit => "orbit",
        }
    }
}

const ORBIT_PITCH_MIN: f32 = -0.35;
const ORBIT_PITCH_MAX: f32 = 1.4;
const ORBIT_DISTANCE_MIN: f32 = 1.0;
const ORBIT_DISTANCE_MAX: f32 = 40.0;
const ORBIT_TARGET_HEIGHT_MIN: f32 = -1.0;
const ORBIT_TARGET_HEIGHT_MAX: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct OrbitCamera {
    yaw: f32,
    pitch: f32,
    distance: f32,
    target_height: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 2.4,
            pitch: 0.35,
            distance: 6.5,
            target_height: 0.7,
        }
    }
}

fn validate_orbit_camera(
    yaw: f32,
    pitch: f32,
    distance: f32,
    target_height: f32,
) -> Result<OrbitCamera, &'static str> {
    if ![yaw, pitch, distance, target_height]
        .iter()
        .all(|value| value.is_finite())
    {
        return Err("orbit camera values must be finite");
    }
    Ok(OrbitCamera {
        yaw,
        pitch: pitch.clamp(ORBIT_PITCH_MIN, ORBIT_PITCH_MAX),
        distance: distance.clamp(ORBIT_DISTANCE_MIN, ORBIT_DISTANCE_MAX),
        target_height: target_height.clamp(ORBIT_TARGET_HEIGHT_MIN, ORBIT_TARGET_HEIGHT_MAX),
    })
}

fn orbit_camera_json(orbit: &OrbitCamera) -> String {
    serde_json::json!({
        "yaw": orbit.yaw,
        "pitch": orbit.pitch,
        "distance": orbit.distance,
        "targetHeight": orbit.target_height,
    })
    .to_string()
}

fn orbit_camera_pose(position: Vec3, orbit: &OrbitCamera) -> Camera {
    let focus = position + Vec3::Y * orbit.target_height;
    let offset = Vec3::new(
        orbit.yaw.sin() * orbit.pitch.cos(),
        orbit.pitch.sin(),
        orbit.yaw.cos() * orbit.pitch.cos(),
    ) * orbit.distance;
    let eye = focus + offset;
    Camera {
        eye: eye.to_array(),
        target: focus.to_array(),
        fov_y: 1.0,
    }
}

/// Total Drive rig budget: one local driver plus remote slots. The scene/garage
/// path supports up to this many rigs.
const MAX_DRIVE_RIGS: usize = 10;

/// Maximum remote rigs in the Drive viewer, leaving room for the local driver
/// within [`MAX_DRIVE_RIGS`].
const MAX_REMOTE_SLOTS: usize = MAX_DRIVE_RIGS - 1;

fn clamp_remote_slots(remote_slots: Option<usize>) -> usize {
    remote_slots.unwrap_or(0).min(MAX_REMOTE_SLOTS)
}

/// Every Drive slot takes the textured body paint when its own car is
/// paintable. With an explicit paint, the local slot is painted and later
/// slots keep receiving palette colours. Without one, the local slot keeps its
/// factory livery and paintable AI/remote slots receive palette indices 1..9.
/// Non-paintable slots always keep factory livery.
fn drive_paint_hints(slot_paintable: &[bool], car_paint: Option<usize>) -> Vec<bool> {
    slot_paintable
        .iter()
        .enumerate()
        .map(|(slot, &paintable)| paintable && (car_paint.is_some() || slot != 0))
        .collect()
}

/// Deduplicate slot packs by manifest id and source hash. Returns the
/// slot-to-unique-car mapping plus the source index that supplies each unique
/// car, in first-seen order. The local slot is always source index 0.
fn dedupe_slot_keys(keys: &[(String, [u8; 32])]) -> (Vec<usize>, Vec<usize>) {
    let mut index_by_key: HashMap<(String, [u8; 32]), usize> = HashMap::new();
    let mut slot_indices = Vec::with_capacity(keys.len());
    let mut unique_source_indices = Vec::new();
    for (source_index, key) in keys.iter().enumerate() {
        if let Some(&unique_index) = index_by_key.get(key) {
            slot_indices.push(unique_index);
        } else {
            let unique_index = unique_source_indices.len();
            index_by_key.insert(key.clone(), unique_index);
            unique_source_indices.push(source_index);
            slot_indices.push(unique_index);
        }
    }
    (slot_indices, unique_source_indices)
}

struct LocalCarCalibration {
    collision_box: CollisionBox,
    cockpit_dial_offsets: [[f32; 3]; 3],
}

/// Applies the existing cockpit heuristics, then any explicit per-car
/// calibration from the manifest. Calibration wins over the heuristics.
fn apply_local_car_calibration(
    tuning: &mut TuningConfig,
    bounds: &sim_types::Aabb,
    has_body_interior: bool,
    mass: f32,
    calibration: Option<&CarCalibration>,
) -> LocalCarCalibration {
    let mut collision_box = CollisionBox::from_aabb(bounds);
    if has_body_interior {
        tuning.camera.cockpit.eye = [-0.4, 1.10, 0.1];
        tuning.camera.cockpit.target = [-0.4, 1.00, -20.3];
        tuning.camera.cockpit.fov_y = 1.0;
    }
    if mass < 900.0 {
        tuning.camera.cockpit.eye = [0.0, 0.84, 0.16];
        tuning.camera.cockpit.target = [0.0, 0.78, -20.0];
        tuning.camera.cockpit.fov_y = 1.0;
    }
    let mut cockpit_dial_offsets = [[0.0; 3]; 3];
    if let Some(calibration) = calibration {
        if let Some(shot) = calibration.cockpit_camera.as_ref() {
            tuning.camera.cockpit = CameraShot {
                eye: shot.eye,
                target: shot.target,
                fov_y: shot.fov_y.clamp(0.1, 3.0),
            };
        }
        if let Some(shot) = calibration.bonnet_camera.as_ref() {
            tuning.camera.bonnet = CameraShot {
                eye: shot.eye,
                target: shot.target,
                fov_y: shot.fov_y.clamp(0.1, 3.0),
            };
        }
        if let Some(dash) = calibration.dash.as_ref() {
            cockpit_dial_offsets = [dash.speed, dash.rpm, dash.gear];
        }
        if let Some(box_calibration) = calibration.collision_box.as_ref() {
            collision_box = CollisionBox {
                half_width: box_calibration.half_width,
                half_length: box_calibration.half_length,
                center_x: box_calibration.center_x,
                center_z: box_calibration.center_z,
            };
        }
    }
    LocalCarCalibration {
        collision_box,
        cockpit_dial_offsets,
    }
}

/// Parsed track/car packs plus the derived configuration shared by the eager
/// flat/dual constructor and the lazy `prepare_xr` path.
///
/// The track pack bytes are consumed during parsing and dropped before this
/// value exists, so a flat-only [`DriveViewer`] never retains the large pack
/// buffers just in case XR starts later. Both scene builders run from the same
/// value, keeping the flat and external mesh indices identical.
struct DrivePackData {
    tuning: TuningConfig,
    track_visual: sim_types::TrackVisual,
    track_metadata: sim_types::TrackMetadata,
    track_collision: sim_types::TrackCollision,
    track_manifest: sim_types::AssetManifest,
    race: Option<RaceData>,
    surface_names: Vec<String>,
    remote_slots: usize,
    slot_count: usize,
    slot_car_ids: Vec<String>,
    slot_car_indices: Vec<usize>,
    unique_packs: Vec<GaragePack>,
    car_calibration: Option<CarCalibration>,
    cockpit_dial_offsets: [[f32; 3]; 3],
    collision_box: CollisionBox,
    car_bay: usize,
    color_offset: usize,
    paint_hints: Vec<bool>,
    conifer_trees: bool,
    omitted_prop_tree_meshes: usize,
}

impl DrivePackData {
    #[allow(clippy::too_many_arguments)]
    fn parse(
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
        conifer_trees: bool,
    ) -> Result<Self, JsValue> {
        let mut tuning = tuning_json
            .and_then(|json| serde_json::from_str::<TuningConfig>(&json).ok())
            .unwrap_or_default();
        tuning.sanitize();
        let track_bytes = track_pack_bytes.to_vec();
        let track_pack = sim_asset::Pack::from_bytes(&track_bytes).map_err(js_error)?;
        if track_pack.kind() != sim_types::AssetKind::Track {
            return Err(JsValue::from_str(
                "expected a track pack for the first argument",
            ));
        }
        let track_visual = track_pack.track_visual_owned().map_err(js_error)?;
        let has_authored_placements = track_visual
            .meshes
            .iter()
            .any(|mesh| mesh.name == "tree_placements");
        let omitted_prop_tree_meshes = if conifer_trees || has_authored_placements {
            track_visual
                .meshes
                .iter()
                .filter(|mesh| mesh.name.starts_with("prop_tree_"))
                .count()
        } else {
            0
        };
        let track_metadata = track_pack.track_metadata_owned().map_err(js_error)?;
        let track_collision = track_pack.track_collision_owned().map_err(js_error)?;
        let race = track_pack.track_race_owned().map_err(js_error)?;
        let track_manifest = track_pack.manifest().clone();
        drop(track_pack);
        drop(track_bytes);
        let surface_names = track_metadata
            .surfaces
            .iter()
            .map(|surface| surface.name.clone())
            .collect::<Vec<_>>();

        let remote_slots = clamp_remote_slots(remote_slots);
        let slot_count = 1 + remote_slots;
        if slot_car_packs.length() as usize != slot_count {
            return Err(JsValue::from_str(&format!(
                "expected {slot_count} car packs for {slot_count} Drive slots (local + {remote_slots} remote), got {}",
                slot_car_packs.length()
            )));
        }
        if slot_paintable.length() as usize != slot_count {
            return Err(JsValue::from_str(&format!(
                "expected {slot_count} slot paintable flags, got {}",
                slot_paintable.length()
            )));
        }
        let mut parsed_packs = Vec::with_capacity(slot_count);
        for index in 0..slot_count {
            let value = slot_car_packs.get(index as u32);
            if value.is_null() || value.is_undefined() {
                return Err(JsValue::from_str(&format!(
                    "slot {index} car pack is missing"
                )));
            }
            let car_bytes = js_sys::Uint8Array::new(&value).to_vec();
            let pack = parse_garage_pack(&car_bytes).map_err(|error| {
                let message = error
                    .as_string()
                    .unwrap_or_else(|| "invalid car pack".to_string());
                JsValue::from_str(&format!("slot {index}: {message}"))
            })?;
            parsed_packs.push(pack);
        }
        let mut slot_paintable_flags = Vec::with_capacity(slot_count);
        for index in 0..slot_count {
            let value = slot_paintable.get(index as u32);
            slot_paintable_flags.push(value.as_bool().unwrap_or(false));
        }
        let keys = parsed_packs
            .iter()
            .map(|pack| (pack.manifest.id.clone(), pack.manifest.source_hash))
            .collect::<Vec<_>>();
        let slot_car_ids = keys.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
        let (slot_car_indices, unique_source_indices) = dedupe_slot_keys(&keys);
        let mut source_packs = parsed_packs.into_iter().map(Some).collect::<Vec<_>>();
        let unique_packs = unique_source_indices
            .into_iter()
            .map(|index| {
                source_packs[index]
                    .take()
                    .expect("unique slot pack source is present")
            })
            .collect::<Vec<_>>();
        let local_pack = &unique_packs[0];
        let car_calibration = local_pack.manifest.calibration.clone();
        let LocalCarCalibration {
            collision_box,
            cockpit_dial_offsets,
        } = apply_local_car_calibration(
            &mut tuning,
            &local_pack.manifest.bounds,
            local_pack
                .visual
                .meshes
                .iter()
                .any(|mesh| mesh.name == "body_interior"),
            local_pack.physics.mass,
            car_calibration.as_ref(),
        );

        let local_palette = palette_for(&slot_car_ids[0]);
        let car_bay = car_bay.unwrap_or(0) % FALLBACK_PALETTE.len();
        let color_offset = car_paint
            .map(|paint| paint % local_palette.len())
            .unwrap_or(if remote_slots == 0 { car_bay } else { 0 });
        let paint_hints = drive_paint_hints(&slot_paintable_flags, car_paint);
        Ok(Self {
            tuning,
            track_visual,
            track_metadata,
            track_collision,
            track_manifest,
            race,
            surface_names,
            remote_slots,
            slot_count,
            slot_car_ids,
            slot_car_indices,
            unique_packs,
            car_calibration,
            cockpit_dial_offsets,
            collision_box,
            car_bay,
            color_offset,
            paint_hints,
            conifer_trees,
            omitted_prop_tree_meshes,
        })
    }

    fn build_scene(&self) -> Result<Scene, JsValue> {
        let cars = self
            .unique_packs
            .iter()
            .map(|pack| garage::GarageCar {
                physics: &pack.physics,
                visual: &pack.visual,
                manifest: &pack.manifest,
            })
            .collect::<Vec<_>>();
        let build = if self.conifer_trees {
            Scene::build_garage_conifer
        } else {
            Scene::build_garage
        };
        let mut scene = build(
            &self.track_visual,
            &self.track_metadata,
            &self.track_collision,
            &self.track_manifest,
            &cars,
            self.slot_count,
            self.color_offset,
            false,
            true,
            &self.paint_hints,
            Some(&self.slot_car_indices),
        )
        .map_err(|error| JsValue::from_str(&error))?;
        append_collision_fill_mesh(&mut scene);
        Ok(scene)
    }
}

#[wasm_bindgen]
pub struct DriveViewer {
    renderers: RendererSet,
    vehicle: Vehicle,
    previous_state: sim_core::VehicleState,
    rigs: Vec<CarRig>,
    local_slot: usize,
    remote_visible: Vec<bool>,
    remote_ghost: Vec<bool>,
    remote_states: Vec<Option<VehicleState>>,
    spectator_slot: Option<usize>,
    info: String,
    accumulator: f32,
    last_time: Option<f64>,
    last_camera_time: Option<f64>,
    step_times: Vec<f32>,
    track_id: String,
    car_id: String,
    slot_car_ids: Vec<String>,
    race: Option<RaceData>,
    race_tracker: Option<RaceTracker>,
    start_grid: Vec<SpawnPoint>,
    track_source_hash: [u8; 32],
    car_bay: usize,
    color_offset: usize,
    texture_paint: bool,
    camera_mode: CameraMode,
    orbit_camera: OrbitCamera,
    chase: ChaseAnimation,
    brake_lights_on: bool,
    reverse_lights_on: bool,
    surface_names: Vec<String>,
    particles: ParticleSystem,
    remote_particles: Vec<ParticleSystem>,
    particle_instances: Vec<ParticleInstance>,
    particle_quality: ParticleQuality,
    particle_tuning: ParticleTuning,
    remote_particle_tuning: ParticleTuning,
    last_particle_time: Option<f64>,
    tuning: TuningConfig,
    cockpit_dial_offsets: [[f32; 3]; 3],
    car_calibration: Option<CarCalibration>,
    track_shadow_center: Vec3,
    track_shadow_half: f32,
    tree_high_meshes: Vec<usize>,
    tree_low_meshes: Vec<usize>,
    tree_card_meshes: Vec<usize>,
    tree_detail: TreeDetail,
    conifer_trees: bool,
    authored_trees: usize,
    omitted_prop_tree_meshes: usize,
    legacy_static_tree_meshes: usize,
    racing_line_mesh: Option<usize>,
    racing_line_visible: bool,
    collision_box: CollisionBox,
    collision_fill_mesh: Option<usize>,
    collision_overlay: CollisionOverlayFlags,
    body_visible: bool,
    #[cfg(feature = "xr-external")]
    xr_target: Option<crate::external::ExternalTarget>,
    /// T3e spike-only: optional car-local anchor (centre) for the XR overlay.
    #[cfg(feature = "xr-external")]
    xr_overlay_anchor: Option<[f32; 3]>,
    /// T3e spike-only: overlay panel width/height in car-local metres.
    #[cfg(feature = "xr-external")]
    xr_overlay_panel: [f32; 2],
}

#[wasm_bindgen]
impl DriveViewer {
    #[allow(clippy::too_many_arguments)]
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
    ) -> Result<DriveViewer, JsValue> {
        Self::create_internal(
            canvas,
            None,
            track_pack_bytes,
            slot_car_packs,
            car_bay,
            tuning_json,
            remote_slots,
            car_paint,
            slot_paintable,
            false,
            false,
            false,
        )
        .await
    }

    /// Build the production Drive viewer with optional conifer card trees.
    /// `tree_mode = "conifer"` asks for the procedural Klamtii mass foliage
    /// (authored `tree_placements` still take precedence when present); every
    /// other value keeps the legacy scene unless the pack has authored trees.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_with_trees(
        canvas: web_sys::HtmlCanvasElement,
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
        tree_mode: Option<String>,
    ) -> Result<DriveViewer, JsValue> {
        let conifer_trees = tree_mode
            .as_deref()
            .is_some_and(|mode| mode.eq_ignore_ascii_case("conifer"));
        Self::create_internal(
            canvas,
            None,
            track_pack_bytes,
            slot_car_packs,
            car_bay,
            tuning_json,
            remote_slots,
            car_paint,
            slot_paintable,
            false,
            false,
            conifer_trees,
        )
        .await
    }

    /// T3e spike: build one Drive viewer that owns both render backends.
    ///
    /// `xr_canvas` is a hidden WebGL2 canvas (created with `xrCompatible:
    /// true`) that the external renderer uses for adapter discovery and for the
    /// `XRWebGLLayer` framebuffer. The flat path keeps rendering to `canvas`
    /// with WebGPU where available; the XR path is only encoded when the page
    /// calls [`DriveViewer::render_xr`] after selecting the external
    /// presentation.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_dual(
        canvas: web_sys::HtmlCanvasElement,
        xr_canvas: web_sys::HtmlCanvasElement,
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
    ) -> Result<DriveViewer, JsValue> {
        Self::create_internal(
            canvas,
            Some(xr_canvas),
            track_pack_bytes,
            slot_car_packs,
            car_bay,
            tuning_json,
            remote_slots,
            car_paint,
            slot_paintable,
            false,
            true,
            false,
        )
        .await
    }

    /// Shared constructor for the flat surface viewer, the external/XR viewer
    /// and the T3e dual viewer. `external` builds only
    /// [`renderer::Renderer::new_external`]; `dual` builds both renderers and
    /// stores them in a [`RendererSet`].
    #[allow(clippy::too_many_arguments)]
    async fn create_internal(
        canvas: web_sys::HtmlCanvasElement,
        xr_canvas: Option<web_sys::HtmlCanvasElement>,
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
        external: bool,
        dual: bool,
        conifer_trees: bool,
    ) -> Result<DriveViewer, JsValue> {
        let data = DrivePackData::parse(
            track_pack_bytes,
            slot_car_packs,
            car_bay,
            tuning_json,
            remote_slots,
            car_paint,
            slot_paintable,
            conifer_trees,
        )?;
        let mut scene = data.build_scene()?;
        // The external backend consumes its own GPU scene, so the dual viewer
        // builds an identical second scene from the same parsed inputs. Mesh
        // indices match the flat scene so the shared `CarRig`s drive both.
        let mut external_scene = if dual {
            Some(data.build_scene()?)
        } else {
            None
        };
        let DrivePackData {
            tuning,
            track_metadata,
            track_collision,
            track_manifest,
            race,
            surface_names,
            remote_slots,
            slot_count,
            slot_car_ids,
            unique_packs,
            car_calibration,
            cockpit_dial_offsets,
            collision_box,
            car_bay,
            color_offset,
            omitted_prop_tree_meshes,
            ..
        } = data;
        let track_source_hash = track_manifest.source_hash;
        let remote_particle_tuning =
            remote_particles_tuning(&tuning.particles, ParticleQuality::High);
        let particle_tuning = local_particles_tuning(&tuning.particles, ParticleQuality::High);
        let mut rigs = std::mem::take(&mut scene.car_rigs);
        if rigs.len() < slot_count {
            return Err(JsValue::from_str("scene did not build enough car rigs"));
        }
        rigs.truncate(slot_count);
        let authored_trees = scene
            .mass_foliage
            .as_ref()
            .map(|mass| mass.authored_trees)
            .unwrap_or(0);
        let legacy_static_tree_meshes = scene
            .meshes
            .iter()
            .filter(|mesh| {
                mesh.name.starts_with("style-foliage-") || mesh.name.starts_with("style-trunks-")
            })
            .count();
        let (tree_high_meshes, tree_low_meshes, tree_card_meshes) = tree_mesh_indices(&scene);
        let mut info = scene.debug_info.clone();
        if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&info) {
            if let Some(object) = value.as_object_mut() {
                object.insert("slots".to_string(), serde_json::json!(&slot_car_ids));
            }
            info = value.to_string();
        }
        let start_grid = track_metadata.start_grid.clone();
        let collider = TrackCollider::from_collision(&track_collision, &track_metadata);
        let mut spawn = track_metadata
            .spawns
            .first()
            .cloned()
            .ok_or_else(|| JsValue::from_str("track has no spawn point"))?;
        let spawn_rotation = Quat::from_xyzw(
            spawn.rotation_xyzw[0],
            spawn.rotation_xyzw[1],
            spawn.rotation_xyzw[2],
            spawn.rotation_xyzw[3],
        );
        let spawn_rotation = if spawn_rotation.length_squared() > 1e-8 {
            spawn_rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        spawn.rotation_xyzw =
            (Quat::from_rotation_y(std::f32::consts::PI) * spawn_rotation).to_array();
        let local_pack = unique_packs
            .into_iter()
            .next()
            .expect("deduped slot packs include the local car");
        let car_id = local_pack.manifest.id;
        let diff_lock = local_pack.manifest.differential.unwrap_or(0.0);
        let mut vehicle = Vehicle::new(local_pack.physics, collider, &spawn);
        vehicle.set_default_diff_lock(diff_lock);
        vehicle.set_collision_box(collision_box);
        vehicle.set_physics_tuning(&tuning.physics);
        for _ in 0..500 {
            vehicle.step(Controls::default());
        }
        let (track_shadow_center, track_shadow_half) =
            track_region(&track_collision, &track_metadata);
        let region_half = track_shadow_half;
        let baked_half_extent = if tuning.gpu.baked_half_extent > 0.0 {
            tuning
                .gpu
                .baked_half_extent
                .clamp(10.0, region_half.max(10.0))
        } else {
            region_half
        };
        let region_center = vehicle.state.position.to_array();
        let ground_y = vehicle
            .state
            .wheels
            .iter()
            .filter(|wheel| wheel.contact)
            .map(|wheel| wheel.contact_point.y)
            .fold(f32::INFINITY, f32::min);
        let ground_y = if ground_y.is_finite() {
            ground_y
        } else {
            region_center[1]
        };
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);
        let texture_paint = scene
            .garage_bays
            .first()
            .is_some_and(|bay| bay.original_body_texture.is_some());
        let racing_line_mesh = mesh_index_by_name(&scene, "racing_line");
        let collision_fill_mesh = mesh_index_by_name(&scene, COLLISION_FILL_MESH_NAME);
        let mut renderers = if dual {
            let xr_canvas =
                xr_canvas.ok_or_else(|| JsValue::from_str("create_dual requires an XR canvas"))?;
            let xr_width = xr_canvas.width().max(1);
            let xr_height = xr_canvas.height().max(1);
            let flat = renderer::Renderer::new(canvas, width, height, scene, &tuning.gpu).await?;
            let external = renderer::Renderer::new_external(
                xr_canvas,
                xr_width,
                xr_height,
                external_scene
                    .take()
                    .ok_or_else(|| JsValue::from_str("dual viewer is missing its XR scene"))?,
                &tuning.gpu,
            )
            .await?;
            RendererSet::dual(flat, external)
        } else if external {
            RendererSet::external(
                renderer::Renderer::new_external(canvas, width, height, scene, &tuning.gpu).await?,
            )
        } else {
            RendererSet::flat(
                renderer::Renderer::new(canvas, width, height, scene, &tuning.gpu).await?,
            )
        };
        if external || dual {
            // XR presentation: the outline/toon pass and the static debug line
            // geometry are off. Grass follows the viewer's grass settings so
            // the user's choices apply in XR too. The surface path's defaults
            // are untouched.
            renderers.set_external_outline_enabled(false);
            renderers.set_external_lines_visible(false);
        }
        renderers.set_baked_region(track_shadow_center, baked_half_extent, ground_y);
        if conifer_trees || authored_trees > 0 {
            // Drive conifer mode / authored card trees default to high quality
            // and the 12-layer mass used by the look test; authored trees
            // clamp to their single always-enabled layer. Pages can still
            // override via set_tree_mass / set_vegetation_tier.
            renderers.set_conifer_quality(crate::vegetation::ConiferQuality::High);
            renderers.set_tree_mass(12);
        }
        set_tree_visibility(
            &mut renderers,
            &tree_high_meshes,
            &tree_low_meshes,
            &tree_card_meshes,
            TreeDetail::High,
        );
        if let Some(index) = collision_fill_mesh {
            renderers.set_mesh_visible(index, false);
        }

        let previous_state = vehicle.state;
        let race_tracker = race.as_ref().map(RaceTracker::new);
        let mut drive = DriveViewer {
            renderers,
            vehicle,
            previous_state,
            rigs,
            local_slot: 0,
            remote_visible: vec![false; slot_count],
            remote_ghost: vec![false; slot_count],
            remote_states: vec![None; slot_count],
            spectator_slot: None,
            info,
            accumulator: 0.0,
            last_time: None,
            last_camera_time: None,
            step_times: Vec::with_capacity(256),
            track_id: track_manifest.id,
            car_id,
            slot_car_ids,
            race,
            race_tracker,
            start_grid,
            track_source_hash,
            car_bay,
            color_offset,
            texture_paint,
            camera_mode: CameraMode::Chase,
            orbit_camera: OrbitCamera::default(),
            chase: ChaseAnimation::default(),
            brake_lights_on: false,
            reverse_lights_on: false,
            surface_names,
            particles: ParticleSystem::new(),
            remote_particles: (0..slot_count).map(|_| ParticleSystem::new()).collect(),
            particle_instances: Vec::with_capacity(crate::particles::MAX_PARTICLES),
            particle_quality: ParticleQuality::High,
            particle_tuning,
            remote_particle_tuning,
            last_particle_time: None,
            tuning,
            cockpit_dial_offsets,
            car_calibration,
            track_shadow_center: Vec3::from_array(track_shadow_center),
            track_shadow_half,
            tree_high_meshes,
            tree_low_meshes,
            tree_card_meshes,
            tree_detail: TreeDetail::High,
            conifer_trees,
            authored_trees,
            omitted_prop_tree_meshes,
            legacy_static_tree_meshes,
            racing_line_mesh,
            racing_line_visible: true,
            collision_box,
            collision_fill_mesh,
            collision_overlay: CollisionOverlayFlags::default(),
            body_visible: true,
            #[cfg(feature = "xr-external")]
            xr_target: None,
            #[cfg(feature = "xr-external")]
            xr_overlay_anchor: None,
            #[cfg(feature = "xr-external")]
            xr_overlay_panel: [0.5, 0.32],
        };
        drive.renderers.set_shadow_tuning(&drive.tuning.shadows);
        drive
            .renderers
            .set_particle_render_tuning(&drive.tuning.particles.render);
        drive.renderers.set_terrain_tuning(&drive.tuning.terrain);
        drive.renderers.set_sky_tuning(&drive.tuning.sky);
        for slot in 1..=remote_slots {
            let _ = drive.set_remote_visible(slot, false);
        }
        drive.update_dashboard_visibility();
        drive.write_initial_pose()?;
        Ok(drive)
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        self.renderers.resize(width, height);
    }

    pub fn tree_detail(&self) -> String {
        self.tree_detail.as_str().to_string()
    }

    pub fn set_tree_detail(&mut self, detail: &str) -> Result<(), JsValue> {
        let next = TreeDetail::parse(detail)
            .ok_or_else(|| JsValue::from_str("expected high, low, or cards"))?;
        if next == self.tree_detail {
            return Ok(());
        }
        self.tree_detail = next;
        let tree_high_meshes = std::mem::take(&mut self.tree_high_meshes);
        let tree_low_meshes = std::mem::take(&mut self.tree_low_meshes);
        let tree_card_meshes = std::mem::take(&mut self.tree_card_meshes);
        set_tree_visibility(
            &mut self.renderers,
            &tree_high_meshes,
            &tree_low_meshes,
            &tree_card_meshes,
            next,
        );
        self.tree_high_meshes = tree_high_meshes;
        self.tree_low_meshes = tree_low_meshes;
        self.tree_card_meshes = tree_card_meshes;
        Ok(())
    }

    pub fn racing_line_visible(&self) -> bool {
        self.racing_line_visible
    }

    pub fn set_racing_line_visible(&mut self, visible: bool) {
        self.racing_line_visible = visible;
        if let Some(index) = self.racing_line_mesh {
            self.renderers.set_mesh_visible(index, visible);
        }
    }

    pub fn set_tree_mass(&mut self, layers: u32) -> u32 {
        self.renderers.set_tree_mass(layers)
    }

    pub fn set_tree_style(&mut self, style: &str) -> Result<(), JsValue> {
        let style = TreeStyle::parse(style)
            .ok_or_else(|| JsValue::from_str("expected conifer/new or legacy/old/broadleaf"))?;
        self.renderers.set_tree_style(style == TreeStyle::Legacy);
        Ok(())
    }

    pub fn set_vegetation_tier(&mut self, tier: &str) {
        self.renderers
            .set_conifer_quality(VegetationTier::parse(tier).conifer_quality());
    }

    /// Tree rendering status for validation and the Drive page: tree mode
    /// (authored/conifer/legacy), omitted pack tree count, quality, max
    /// distance, and mass counts.
    pub fn tree_info(&self) -> String {
        let quality = self.renderers.conifer_quality();
        let active_instances = self.renderers.tree_mass_active_instances();
        let card_mode = self.conifer_trees || self.authored_trees > 0;
        let active_trees = if card_mode {
            active_instances / crate::vegetation::CONIFER_CARDS_PER_TREE as u32
        } else {
            0
        };
        // Conifers always draw the fixed two-card cross: every active tree is
        // "near" and there is no far billboard tier.
        let near_trees = active_trees;
        let far_trees = 0u32;
        let visible_triangles = active_instances * 2;
        let mode = if self.authored_trees > 0 {
            "authored"
        } else if self.conifer_trees {
            "conifer"
        } else {
            "legacy"
        };
        serde_json::json!({
            "mode": mode,
            "treeMode": mode,
            "treeStyle": if card_mode { "conifer" } else { "legacy" },
            "authoredTrees": self.authored_trees,
            "authoredCards": self.authored_trees * crate::vegetation::CONIFER_CARDS_PER_TREE,
            "coniferQuality": quality.as_str(),
            "maxDistance": quality.max_distance(),
            "propTreeMeshesOmitted": self.omitted_prop_tree_meshes,
            "legacyStaticTreeMeshes": self.legacy_static_tree_meshes,
            "mass": {
                "maxLayers": self.renderers.tree_mass_max_layers(),
                "requestedLayers": self.renderers.tree_mass_requested_layers(),
                "coniferActiveLayers": self.renderers.conifer_active_layers(),
                "nearTrees": near_trees,
                "farTrees": far_trees,
                "nearCards": near_trees * 2,
                "farCards": far_trees,
                "activeTrees": active_trees,
                "visibleTriangles": visible_triangles,
                "instances": self.renderers.tree_mass_instance_count(),
                "coniferInstances": self.renderers.tree_mass_instance_count(),
                "legacyInstances": self.renderers.legacy_tree_mass_instance_count(),
                "activeInstances": active_instances,
            },
        })
        .to_string()
    }

    /// Overrides the local car's effective planar collision box. Values are
    /// car-local metres with positive half extents; no skin is added.
    pub fn set_collision_box(
        &mut self,
        half_width: f32,
        half_length: f32,
        center_x: f32,
        center_z: f32,
    ) -> Result<(), JsValue> {
        let collision_box = validate_collision_box(half_width, half_length, center_x, center_z)
            .map_err(JsValue::from_str)?;
        self.collision_box = collision_box;
        self.vehicle.set_collision_box(collision_box);
        self.update_collision_debug();
        self.update_collision_fill();
        Ok(())
    }

    /// Current effective collision box as camelCase JSON.
    pub fn collision_box(&self) -> String {
        collision_box_json(&self.collision_box)
    }

    /// Calibration baked into the local car pack, serialized as snake_case
    /// JSON (`"null"` when absent).
    pub fn car_calibration(&self) -> String {
        car_calibration_json(&self.car_calibration)
    }

    /// Toggles the collision-box wireframe overlay. Inert when disabled; it
    /// only writes the dynamic debug-line buffer and never changes scene
    /// meshes or normal rendering.
    pub fn set_collision_debug(&mut self, enabled: bool) {
        self.collision_overlay.wireframe = enabled;
        self.renderers.set_debug_lines_visible(enabled);
        if enabled {
            self.update_collision_debug();
        } else {
            self.renderers.set_debug_lines(&[]);
        }
    }

    /// Toggles the semi-transparent collision-box fill overlay and refreshes
    /// its mesh visibility and transform immediately.
    pub fn set_collision_fill(&mut self, enabled: bool) {
        self.collision_overlay.fill = enabled;
        self.update_collision_fill();
    }

    /// Current collision overlay state as camelCase JSON.
    pub fn collision_overlay(&self) -> String {
        collision_overlay_json(
            self.collision_overlay.wireframe,
            self.collision_overlay.fill,
            collision_fill_alpha(),
        )
    }

    fn update_collision_debug(&mut self) {
        if !self.collision_overlay.wireframe {
            return;
        }
        let mut lines =
            Vec::with_capacity(COLLISION_DEBUG_EDGES * 2 * (1 + self.remote_states.len()));
        append_collision_debug_box(&mut lines, &self.vehicle.state, self.collision_box);
        for slot in 0..self.rigs.len() {
            if slot == self.local_slot {
                continue;
            }
            if !self.remote_visible.get(slot).copied().unwrap_or(false) {
                continue;
            }
            if let Some(state) = self.remote_states[slot] {
                append_collision_debug_box(&mut lines, &state, self.collision_box);
            }
        }
        self.renderers.set_debug_lines(&lines);
    }

    fn update_collision_fill(&mut self) {
        let state = self.vehicle.state;
        update_collision_fill_overlay(
            &mut self.renderers,
            self.collision_fill_mesh,
            self.collision_overlay.fill,
            &state,
            self.collision_box,
        );
    }

    fn update_race_tracker(&mut self) {
        let position = self.vehicle.state.position;
        let tick = self.vehicle.state.tick;
        if let Some(tracker) = self.race_tracker.as_mut() {
            tracker.update(position, tick);
        }
    }

    fn reset_race_tracker(&mut self) {
        if let Some(tracker) = self.race_tracker.as_mut() {
            tracker.reset();
        }
    }

    pub fn reset(&mut self) {
        self.vehicle.reset();
        for _ in 0..500 {
            self.vehicle.step(Controls::default());
        }
        self.previous_state = self.vehicle.state;
        self.reset_race_tracker();
        self.accumulator = 0.0;
        self.last_time = None;
        self.last_camera_time = None;
        self.last_particle_time = None;
        self.step_times.clear();
        self.particles.clear();
        self.set_brake_lights(0.0);
        self.set_reverse_lights(false);
        self.update_visuals();
        self.update_camera(None);
        let _ = self.renderers.render();
    }

    pub fn update(
        &mut self,
        time_seconds: f64,
        throttle: f32,
        brake: f32,
        steering: f32,
        gear: i32,
    ) -> Result<(), JsValue> {
        self.update_with_clutch(time_seconds, throttle, brake, steering, gear, 0.0, 0.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_with_clutch(
        &mut self,
        time_seconds: f64,
        throttle: f32,
        brake: f32,
        steering: f32,
        gear: i32,
        clutch: f32,
        handbrake: f32,
    ) -> Result<(), JsValue> {
        let dt = match self.last_time {
            Some(last) => ((time_seconds - last).max(0.0) as f32).min(0.05),
            None => 0.0,
        };
        self.last_time = Some(time_seconds);
        self.accumulator += dt;
        self.set_brake_lights(brake.max(handbrake));
        self.set_reverse_lights(gear == -1);

        let controls = Controls {
            steering,
            throttle,
            brake,
            clutch,
            gear,
            handbrake,
        };

        let mut steps = 0;
        let chase_tuning = self.tuning.camera.chase;
        while self.accumulator >= FIXED_DT && steps < 25 {
            let start = performance_now();
            self.previous_state = self.vehicle.state;
            self.vehicle.step(controls);
            if self.camera_mode == CameraMode::Chase {
                self.chase.push_impulse(
                    self.vehicle.state.velocity - self.previous_state.velocity,
                    &chase_tuning,
                );
            }
            self.update_race_tracker();
            let elapsed = (performance_now() - start) as f32;
            if self.step_times.len() >= 250 {
                self.step_times.remove(0);
            }
            self.step_times.push(elapsed);
            self.accumulator -= FIXED_DT;
            steps += 1;
        }
        if steps == 25 && self.accumulator > FIXED_DT {
            self.accumulator = 0.0;
        }

        self.update_visuals();
        self.update_camera(Some(dt));
        self.renderers.render()
    }

    pub fn simulate(
        &mut self,
        seconds: f32,
        throttle: f32,
        brake: f32,
        steering: f32,
        gear: i32,
    ) -> u32 {
        self.simulate_with_clutch(seconds, throttle, brake, steering, gear, 0.0, 0.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn simulate_with_clutch(
        &mut self,
        seconds: f32,
        throttle: f32,
        brake: f32,
        steering: f32,
        gear: i32,
        clutch: f32,
        handbrake: f32,
    ) -> u32 {
        let steps = ((seconds.clamp(0.0, 120.0) / FIXED_DT) as u32).min(60_000);
        self.set_brake_lights(brake.max(handbrake));
        self.set_reverse_lights(gear == -1);
        let controls = Controls {
            steering,
            throttle,
            brake,
            clutch,
            gear,
            handbrake,
        };
        for _ in 0..steps {
            self.vehicle.step(controls);
            self.update_race_tracker();
        }
        self.previous_state = self.vehicle.state;
        self.update_visuals();
        self.update_camera(None);
        let _ = self.renderers.render();
        self.vehicle.state.tick as u32
    }

    /// Renders the current scene and camera without stepping physics or
    /// updating state.
    ///
    /// The page calls this after changing camera mode while the flat Drive
    /// loop is paused (for example while the in-game menu is open), so the new
    /// view appears immediately. It uses the same flat render path as the drive
    /// loop; while an external/XR target is active that path is gated and XR
    /// keeps its own rendering loop.
    pub fn render_current(&mut self) -> Result<(), JsValue> {
        self.renderers.render()
    }

    pub fn render_remote(&mut self, frame: &[f32]) -> Result<(), JsValue> {
        let remote = state_from_frame(frame)?;
        // The worker/SAB path replaces the whole state each frame, so capture the
        // previous velocity and clock state before the overwrite to drive the
        // same chase animation used by the main-thread path.
        let prev_velocity = self.vehicle.state.velocity;
        let had_camera_time = self.last_camera_time.is_some();
        self.vehicle.state = remote;
        self.update_race_tracker();
        self.last_time = None;
        self.accumulator = 0.0;
        self.set_brake_lights(frame[snapshot::BRAKE]);
        self.set_reverse_lights(remote.gear == -1);
        let now = performance_now() / 1000.0;
        let dt = camera_step_dt(self.last_camera_time, now);
        self.last_camera_time = Some(now);
        if self.camera_mode == CameraMode::Chase && had_camera_time && dt > 0.0 {
            let chase_tuning = self.tuning.camera.chase;
            self.chase
                .push_impulse(remote.velocity - prev_velocity, &chase_tuning);
        }
        // The worker path already applies one tick-timeline interpolation delay
        // upstream, so all camera shots draw the incoming remote pose directly.
        // visual_pose() reads previous_state while last_time is None.
        self.previous_state = remote;
        self.update_visuals();
        if dt > 0.0 {
            self.update_camera(Some(dt));
        } else {
            self.update_camera(None);
        }
        self.renderers.render()
    }

    pub fn set_remote_visible(&mut self, slot: usize, visible: bool) -> Result<(), JsValue> {
        if slot == self.local_slot {
            return Ok(());
        }
        let Some(rig) = self.rigs.get(slot) else {
            return Err(JsValue::from_str("remote slot is out of range"));
        };
        set_rig_exterior_visible(&mut self.renderers, rig, visible);
        self.remote_visible[slot] = visible;
        if !visible {
            self.remote_states[slot] = None;
            self.remote_particles[slot].clear();
        }
        Ok(())
    }

    /// Marks a remote rig as a stale-stream ghost (translucent) or restores it.
    ///
    /// The ghost keeps the last rendered pose so contact-focused debugging can
    /// see where the opponent was when the stream went stale. It is visual only
    /// and does not affect contact or race state.
    pub fn set_remote_ghost(&mut self, slot: usize, ghost: bool) -> Result<(), JsValue> {
        if slot == self.local_slot {
            return Ok(());
        }
        let Some(rig) = self.rigs.get(slot) else {
            return Err(JsValue::from_str("remote slot is out of range"));
        };
        if self.remote_ghost[slot] == ghost {
            return Ok(());
        }
        self.remote_ghost[slot] = ghost;
        set_rig_ghost(&mut self.renderers, rig, ghost);
        Ok(())
    }

    pub fn set_remote_state(&mut self, slot: usize, frame: &[f32]) -> Result<(), JsValue> {
        if slot == self.local_slot {
            return Ok(());
        }
        if slot >= self.rigs.len() {
            return Err(JsValue::from_str("remote slot is out of range"));
        }
        let remote = state_from_frame(frame)?;
        let brake = frame[snapshot::BRAKE];
        let was_hidden = !self.remote_visible[slot];
        self.remote_visible[slot] = true;
        self.remote_states[slot] = Some(remote);
        if was_hidden {
            set_rig_exterior_visible(&mut self.renderers, &self.rigs[slot], true);
        }
        update_remote_rig(
            &mut self.renderers,
            &self.rigs[slot],
            &remote,
            brake,
            self.camera_mode == CameraMode::Cockpit,
        );
        Ok(())
    }

    /// Points the debug camera at a remote rig, or clears spectator mode.
    ///
    /// A negative slot returns the camera to the local car. Other slots are
    /// validated against the available remote rigs; an invalid or local slot
    /// leaves the viewer unchanged. The camera is updated immediately so the
    /// next render uses the new pose.
    pub fn set_spectator_slot(&mut self, slot: i32) {
        if slot < 0 {
            self.spectator_slot = None;
            self.update_camera(None);
            return;
        }
        let slot = slot as usize;
        if slot == self.local_slot || slot >= self.rigs.len() {
            return;
        }
        self.spectator_slot = Some(slot);
        self.update_camera(None);
    }

    pub fn place_on_grid(&mut self, slot: usize) -> Result<(), JsValue> {
        self.vehicle.place_on_grid(slot);
        for _ in 0..500 {
            self.vehicle.step(Controls::default());
        }
        self.previous_state = self.vehicle.state;
        self.accumulator = 0.0;
        self.last_time = None;
        self.last_camera_time = None;
        self.last_particle_time = None;
        self.step_times.clear();
        self.particles.clear();
        self.set_brake_lights(0.0);
        self.set_reverse_lights(false);
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    /// Places the local car on the unified track start grid.
    ///
    /// The car uses `TrackMetadata.start_grid[slot]`; when the track has a race
    /// layout the spawn is projected onto it with its lateral offset clamped and
    /// oriented to the layout tangent until track-ed grid rotations are fixed
    /// (TD-0021). Without race data the authored grid rotation is used. An empty
    /// start grid falls back to the garage-bay layout, and an out-of-range slot
    /// leaves the viewer unchanged. When race data is present the local tracker
    /// is armed and updated at the grid position, so its state reports lap 1,
    /// the grid progress, and `started = false`.
    pub fn place_on_start_grid(&mut self, slot: u32) {
        let grid = match resolve_start_slot(&self.start_grid, slot as usize) {
            StartSlot::Place(grid) => grid.clone(),
            StartSlot::Fallback => {
                let _ = self.place_on_grid(slot as usize);
                return;
            }
            StartSlot::Invalid => return,
        };
        if let Some(race) = self.race.clone() {
            if self.race_tracker.is_none() {
                self.race_tracker = Some(RaceTracker::new(&race));
            }
            if let Some(tracker) = self.race_tracker.as_mut() {
                place_vehicle_on_race_grid(&mut self.vehicle, tracker, &grid);
            }
        } else {
            place_vehicle_on_standard_grid(&mut self.vehicle, &grid);
        }
        self.previous_state = self.vehicle.state;
        self.accumulator = 0.0;
        self.last_time = None;
        self.last_camera_time = None;
        self.last_particle_time = None;
        self.step_times.clear();
        self.particles.clear();
        self.set_brake_lights(0.0);
        self.set_reverse_lights(false);
        self.update_visuals();
        self.update_camera(None);
        let _ = self.renderers.render();
    }

    /// Alias for [`DriveViewer::place_on_start_grid`] kept for race mode.
    pub fn place_on_race_grid(&mut self, slot: u32) {
        self.place_on_start_grid(slot);
    }

    pub fn set_local_slot(&mut self, slot: usize) -> Result<(), JsValue> {
        if slot >= self.rigs.len() {
            return Err(JsValue::from_str("local slot is out of range"));
        }
        if slot == self.local_slot {
            return Ok(());
        }
        let old = self.local_slot;
        self.local_slot = slot;
        self.remote_visible[old] = false;
        self.remote_states[old] = None;
        self.remote_visible[slot] = true;
        self.remote_states[slot] = None;
        self.remote_particles[old].clear();
        self.remote_particles[slot].clear();
        set_rig_exterior_visible(&mut self.renderers, &self.rigs[old], false);
        set_rig_exterior_visible(&mut self.renderers, &self.rigs[slot], true);
        set_rig_cockpit_visible(&mut self.renderers, &self.rigs[slot], true);
        self.previous_state = self.vehicle.state;
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    pub fn debug_info(&self) -> String {
        self.info.clone()
    }

    pub fn race(&self) -> String {
        race_view_json(self.race.as_ref())
    }

    pub fn race_state(&self) -> String {
        race_state_json(self.race_tracker.as_ref())
    }

    pub fn telemetry(&self) -> String {
        let state = &self.vehicle.state;
        let speed = state.velocity.length();
        let mut times = self.step_times.clone();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        let p50 = percentile(&times, 0.50);
        let p99 = percentile(&times, 0.99);
        let labels = ["FL", "FR", "RL", "RR"];
        let wheels = state
            .wheels
            .iter()
            .enumerate()
            .map(|(index, wheel)| {
                serde_json::json!({
                    "name": labels[index],
                    "contact": wheel.contact,
                    "load": wheel.normal_load,
                    "compression": wheel.suspension_compression,
                    "slipRatio": wheel.slip_ratio,
                    "slipAngle": wheel.slip_angle,
                    "surfaceFriction": wheel.surface_friction,
                    "surfaceId": wheel.surface_id,
                    "surface": self.surface_names.get(wheel.surface_id as usize).cloned().unwrap_or_default(),
                    "steerAngle": wheel.steer_angle,
                    "spinAngle": wheel.spin_angle,
                    "angularVelocity": wheel.angular_velocity,
                })
            })
            .collect::<Vec<_>>();
        let local_car_id = self
            .slot_car_ids
            .get(self.local_slot)
            .map(String::as_str)
            .unwrap_or(&self.car_id);
        let local_palette = palette_for(local_car_id);
        let car_color =
            local_palette[(self.color_offset + self.local_slot) % local_palette.len()].name;
        serde_json::json!({
            "track": self.track_id,
            "car": self.car_id,
            "raceAvailable": self.race.is_some(),
            "raceState": race_state_value(self.race_tracker.as_ref()),
            "layoutId": self
                .race
                .as_ref()
                .map(|race| race.layout.layout_id.as_str()),
            "trackSourceHash": hex_source_hash(&self.track_source_hash),
            "carBay": self.car_bay,
            "localSlot": self.local_slot,
            "remoteSlots": self.rigs.len().saturating_sub(1),
            "remoteCars": self.remote_states.iter().enumerate().filter_map(|(slot, state)| {
                if slot == self.local_slot { return None; }
                state.map(|state| serde_json::json!({
                    "slot": slot,
                    "tick": state.tick,
                    "gear": state.gear,
                    "position": [state.position.x, state.position.y, state.position.z],
                }))
            }).collect::<Vec<_>>(),
            "carColor": car_color,
            "texturePaint": self.texture_paint,
            "shadowMapSize": self.renderers.shadow_map_size(),
            "carShadowMapSize": self.renderers.car_shadow_map_size(),
            "shadowFocus": self.renderers.shadow_focus(),
            "shadowsEnabled": self.renderers.shadows_enabled(),
            "environmentShadowMode": environment_shadow_mode_name(self.renderers.environment_shadow_mode()),
            "carShadowMode": car_shadow_mode_name(self.renderers.effective_car_shadow_mode()),
            "brakeLightsOn": self.brake_lights_on,
            "reverseLightsOn": self.reverse_lights_on,
            "timeOfDay": self.renderers.time_of_day(),
            "sunElevation": self.renderers.sun_elevation(),
            "bakedShadowResolution": self.renderers.baked_resolution(),
            "bakedRegionHalfExtent": self.renderers.baked_region_half_extent(),
            "shadowBakeMs": self.renderers.last_bake_ms(),
            "tick": state.tick,
            "speedKph": speed * 3.6,
            "speedMps": speed,
            "rpm": state.engine_rpm,
            "revLimiterActive": self.vehicle.rev_limiter_active(),
            "gear": state.gear,
            "position": [state.position.x, state.position.y, state.position.z],
            "velocity": [state.velocity.x, state.velocity.y, state.velocity.z],
            "steeringRackTorque": state.steering_rack_torque,
            "yawRate": state.angular_velocity.y,
            "tractionControl": self.vehicle.traction_control(),
            "tractionStrength": self.vehicle.traction_strength(),
            "absControl": self.vehicle.abs_control(),
            "absActive": self.vehicle.abs_active(),
            "stabilityControl": self.vehicle.stability_control(),
            "stabilityStrength": self.vehicle.stability_strength(),
            "steeringSensitivity": self.vehicle.steering_sensitivity(),
            "escActivity": self.vehicle.esc_activity(),
            "debugLinesVisible": self.renderers.lines_visible(),
            "msaaSamples": self.renderers.msaa_samples(),
            "rendererBackend": self.renderers.backend(),
            "rendererFormat": self.renderers.surface_format(),
            "cameraMode": self.camera_mode.as_str(),
            "contacts": state.wheels.iter().filter(|wheel| wheel.contact).count(),
            "particles": self.particles.count(),
            "stepP50Ms": p50,
            "stepP99Ms": p99,
            "wheels": wheels,
        })
        .to_string()
    }

    pub fn info(&self) -> String {
        self.info.clone()
    }

    pub fn set_environment_shadow_mode(&mut self, mode: &str) {
        self.renderers
            .set_environment_shadow_mode(environment_shadow_mode(mode));
    }

    pub fn environment_shadow_mode(&self) -> String {
        environment_shadow_mode_name(self.renderers.environment_shadow_mode()).to_string()
    }

    pub fn set_car_shadow_mode(&mut self, mode: &str) {
        self.renderers
            .set_car_shadow_mode(car_shadow_mode(mode), true);
    }

    pub fn car_shadow_mode(&self) -> String {
        car_shadow_mode_name(self.renderers.car_shadow_mode()).to_string()
    }

    pub fn effective_car_shadow_mode(&self) -> String {
        car_shadow_mode_name(self.renderers.effective_car_shadow_mode()).to_string()
    }

    pub fn set_time_of_day(&mut self, hours: f32) -> f64 {
        let bake_ms = self.renderers.set_time_of_day(hours);
        self.update_visuals();
        self.update_camera(None);
        bake_ms
    }

    pub fn time_of_day(&self) -> f32 {
        self.renderers.time_of_day()
    }

    pub fn baked_resolution(&self) -> u32 {
        self.renderers.baked_resolution()
    }

    pub fn last_bake_ms(&self) -> f64 {
        self.renderers.last_bake_ms()
    }

    pub fn set_camera_mode(&mut self, mode: &str) {
        self.camera_mode = CameraMode::parse(mode);
        self.chase.clear_shake();
        self.last_camera_time = None;
        // Drop any smoothed worker-path pose so the first frame in the new shot
        // snaps to the current raw state instead of blending from stale state.
        self.previous_state = self.vehicle.state;
        self.apply_cockpit_glass_alpha();
        self.update_dashboard_visibility();
        self.update_camera(None);
    }

    fn update_dashboard_visibility(&mut self) {
        let visible = cockpit_interior_visible(self.camera_mode);
        if let Some(index) = self.rigs[self.local_slot].dashboard_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
        if let Some(index) = self.rigs[self.local_slot].speedometer_face_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
        if let Some(index) = self.rigs[self.local_slot].rpm_face_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
        for needle in &self.rigs[self.local_slot].cockpit_needles {
            self.renderers.set_mesh_visible(needle.mesh_index, visible);
        }
        for cover in &self.rigs[self.local_slot].cockpit_covers {
            self.renderers.set_mesh_visible(cover.mesh_index, visible);
        }
        for segment in &self.rigs[self.local_slot].gear_segments {
            self.renderers.set_mesh_visible(
                segment.mesh_index,
                visible && self.vehicle.state.gear == segment.gear,
            );
        }
        if let Some(index) = self.rigs[self.local_slot].steering_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
        for index in &self.rigs[self.local_slot].cabin_meshes {
            self.renderers.set_mesh_visible(*index, visible);
        }
    }

    fn apply_cockpit_glass_alpha(&mut self) {
        if let Some(index) = self.rigs[self.local_slot].glass_mesh_index {
            let alpha = if self.camera_mode == CameraMode::Cockpit {
                self.tuning.camera.cockpit_glass_alpha
            } else {
                1.0
            };
            self.renderers.set_mesh_alpha(index, alpha);
        }
    }

    pub fn set_cockpit_dial_offset(&mut self, source: &str, x: f32, y: f32, z: f32) {
        let index = match source.to_ascii_lowercase().as_str() {
            "speed" => 0,
            "rpm" => 1,
            "gear" => 2,
            _ => return,
        };
        self.cockpit_dial_offsets[index] = [x, y, z];
        self.update_visuals();
    }

    pub fn cockpit_dial_offsets(&self) -> String {
        serde_json::json!({
            "speed": self.cockpit_dial_offsets[0],
            "rpm": self.cockpit_dial_offsets[1],
            "gear": self.cockpit_dial_offsets[2],
        })
        .to_string()
    }

    /// Local car steering wheel placement as
    /// `{"position":[x,y,z],"rotationDeg":[rx,ry,rz],"scale":s}`.
    pub fn steering_wheel(&self) -> String {
        let placement = self
            .rigs
            .get(self.local_slot)
            .map(|rig| rig.steering_placement)
            .unwrap_or(SteeringWheelPlacement::IDENTITY);
        steering_wheel_json(placement)
    }

    /// Live-update the local car steering wheel placement in both flat and XR
    /// renderers. Position/rotation are car-local (rotation in XYZ euler degrees
    /// applied Rz*Ry*Rx) and scale is uniform.
    pub fn set_steering_wheel(
        &mut self,
        position: &[f32],
        rotation_deg: &[f32],
        scale: f32,
    ) -> Result<(), JsValue> {
        let placement =
            validate_steering_wheel(position, rotation_deg, scale).map_err(JsValue::from_str)?;
        if let Some(rig) = self.rigs.get_mut(self.local_slot) {
            set_rig_steering_wheel(rig, placement);
        }
        self.update_visuals();
        Ok(())
    }

    pub fn set_traction_control(&mut self, enabled: bool) {
        self.vehicle.set_traction_control(enabled);
    }

    pub fn set_stability_control(&mut self, enabled: bool) {
        self.vehicle.set_stability_control(enabled);
    }

    pub fn set_traction_strength(&mut self, strength: f32) {
        self.vehicle.set_traction_strength(strength);
    }

    pub fn set_abs_control(&mut self, enabled: bool) {
        self.vehicle.set_abs_control(enabled);
    }

    pub fn set_stability_strength(&mut self, strength: f32) {
        self.vehicle.set_stability_strength(strength);
    }

    pub fn set_steering_sensitivity(&mut self, sensitivity: f32) {
        self.vehicle.set_steering_sensitivity(sensitivity);
    }

    pub fn set_direct_steering(&mut self, enabled: bool) {
        self.vehicle.set_direct_steering(enabled);
    }

    pub fn set_debug_lines_visible(&mut self, visible: bool) {
        self.renderers.set_lines_visible(visible);
    }

    pub fn set_grass_texture_enabled(&mut self, enabled: bool) {
        self.renderers.set_grass_texture_enabled(enabled);
    }

    pub fn set_grass_shader_enabled(&mut self, enabled: bool) {
        self.renderers.set_grass_shader_enabled(enabled);
    }

    pub fn set_grass_distance(&mut self, distance: f32) {
        self.renderers.set_grass_distance(distance);
    }

    pub fn set_grass_density(&mut self, density: f32) {
        self.renderers.set_grass_density(density);
    }

    pub fn set_terrain_tuning(&mut self, variety: f32, paint_mix: f32) {
        self.renderers
            .set_terrain_tuning(&TerrainTuning { variety, paint_mix });
    }

    pub fn set_sky_tuning(&mut self, cloud_cover: f32, softness: f32) {
        self.renderers.set_sky_tuning(&SkyTuning {
            cloud_cover,
            softness,
        });
    }

    /// T3d spike-only: pause or resume flat surface presentation.
    ///
    /// Simulation and state updates continue; only the flat draw and grass
    /// processing are skipped while paused.
    pub fn set_render_paused(&mut self, paused: bool) {
        self.renderers.set_present_enabled(!paused);
    }

    /// T3e spike-only: select which owned backend presents.
    ///
    /// `"external"`/`"xr"` selects the GLES/XR renderer; anything else selects
    /// the flat surface. Switching only changes which backend [`Self::render`]
    /// draws; both keep the same cockpit/dial/scene state because mutations are
    /// fanned out by the shared [`RendererSet`].
    pub fn set_presentation(&mut self, target: &str) {
        self.renderers.set_active(PresentationTarget::parse(target));
    }

    /// T3e spike-only: the active presentation target ("flat" or "external").
    pub fn presentation(&self) -> String {
        match self.renderers.active() {
            PresentationTarget::Flat => "flat".to_string(),
            PresentationTarget::External => "external".to_string(),
        }
    }

    /// T3e spike-only: whether this viewer owns an external/XR backend.
    pub fn has_external_renderer(&self) -> bool {
        self.renderers.has_external()
    }

    pub fn set_shadows_enabled(&mut self, enabled: bool) {
        self.renderers.set_shadows_enabled(enabled);
    }

    pub fn shadows_enabled(&self) -> bool {
        self.renderers.shadows_enabled()
    }

    pub fn set_msaa_samples(&mut self, requested: u32) -> Result<u32, JsValue> {
        let actual = self.renderers.set_msaa_samples(requested);
        self.renderers.render()?;
        Ok(actual)
    }

    pub fn msaa_samples(&self) -> u32 {
        self.renderers.msaa_samples()
    }

    pub fn car_setup(&self) -> String {
        serde_json::to_string(&self.vehicle.setup()).unwrap_or_else(|_| String::from("{}"))
    }

    pub fn default_car_setup(&self) -> String {
        serde_json::to_string(&self.vehicle.default_setup()).unwrap_or_else(|_| String::from("{}"))
    }

    pub fn apply_car_setup(&mut self, json: &str) -> Result<(), JsValue> {
        let tuning: CarTuning = serde_json::from_str(json).map_err(js_error)?;
        self.vehicle.apply_setup(&tuning);
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    pub fn reset_car_setup(&mut self) -> Result<(), JsValue> {
        self.vehicle.reset_setup();
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    pub fn set_speedometer_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), JsValue> {
        let index = self.rigs[self.local_slot].speedometer_face_mesh_index;
        self.set_dial_face_texture(index, width, height, rgba)
    }

    pub fn set_rpm_texture(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), JsValue> {
        let index = self.rigs[self.local_slot].rpm_face_mesh_index;
        self.set_dial_face_texture(index, width, height, rgba)
    }

    fn set_dial_face_texture(
        &mut self,
        index: Option<usize>,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), JsValue> {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return Err(JsValue::from_str("invalid dial texture"));
        }
        if let Some(index) = index {
            let texture = SceneTexture {
                width,
                height,
                rgba8: rgba.to_vec(),
                srgb: true,
            };
            self.renderers.set_mesh_texture(index, &texture);
            self.renderers.render()?;
        }
        Ok(())
    }

    pub fn set_gear_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), JsValue> {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return Err(JsValue::from_str("invalid gear texture"));
        }
        let texture = SceneTexture {
            width,
            height,
            rgba8: rgba.to_vec(),
            srgb: true,
        };
        let indexes: Vec<usize> = self.rigs[self.local_slot]
            .gear_segments
            .iter()
            .map(|segment| segment.mesh_index)
            .collect();
        for index in indexes {
            self.renderers.set_mesh_texture(index, &texture);
        }
        self.renderers.render()
    }

    pub fn set_body_visible(&mut self, visible: bool) {
        self.body_visible = visible;
        self.renderers
            .set_mesh_visible(self.rigs[self.local_slot].body_mesh_index, visible);
        for index in &self.rigs[self.local_slot].extra_body_meshes {
            self.renderers.set_mesh_visible(*index, visible);
        }
        let cabin_visible = visible && cockpit_interior_visible(self.camera_mode);
        for index in &self.rigs[self.local_slot].cabin_meshes {
            self.renderers.set_mesh_visible(*index, cabin_visible);
        }
        if let Some(index) = self.rigs[self.local_slot].glass_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
        if let Some(index) = self.rigs[self.local_slot].brake_light_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
        if let Some(index) = self.rigs[self.local_slot].reverse_light_mesh_index {
            self.renderers.set_mesh_visible(index, visible);
        }
    }

    fn set_brake_lights(&mut self, brake: f32) {
        let on = brake > 0.05;
        if on == self.brake_lights_on {
            return;
        }
        self.brake_lights_on = on;
        if let Some(index) = self.rigs[self.local_slot].brake_light_mesh_index {
            self.renderers
                .set_mesh_emissive(index, if on { [5.0, 0.12, 0.02] } else { [0.0; 3] });
        }
    }

    fn set_reverse_lights(&mut self, on: bool) {
        if on == self.reverse_lights_on {
            return;
        }
        self.reverse_lights_on = on;
        if let Some(index) = self.rigs[self.local_slot].reverse_light_mesh_index {
            self.renderers
                .set_mesh_emissive(index, if on { [3.5, 3.5, 3.5] } else { [0.0; 3] });
        }
    }

    pub fn camera_mode(&self) -> String {
        self.camera_mode.as_str().to_string()
    }

    /// Apply a car-local cockpit eye/target (metres) and vertical FOV for the
    /// active car. The page owns per-car persistence; pass the stored override
    /// after loading or when the driver calibrates the shot in the console.
    pub fn set_cockpit_camera(
        &mut self,
        eye: &[f32],
        target: &[f32],
        fov_y: f32,
    ) -> Result<(), JsValue> {
        let shot = validate_camera_shot(eye, target, fov_y, "cockpit")
            .map_err(|error| JsValue::from_str(&error))?;
        self.tuning.camera.cockpit = shot;
        if self.camera_mode == CameraMode::Cockpit {
            self.update_camera(None);
        }
        Ok(())
    }

    /// Current cockpit shot as `{ "eye": [...], "target": [...], "fovY": n }`.
    pub fn cockpit_camera(&self) -> String {
        cockpit_camera_json(&self.tuning.camera.cockpit)
    }

    /// Apply a car-local bonnet eye/target (metres) and vertical FOV for the
    /// active car.
    pub fn set_bonnet_camera(
        &mut self,
        eye: &[f32],
        target: &[f32],
        fov_y: f32,
    ) -> Result<(), JsValue> {
        let shot = validate_camera_shot(eye, target, fov_y, "bonnet")
            .map_err(|error| JsValue::from_str(&error))?;
        self.tuning.camera.bonnet = shot;
        if self.camera_mode == CameraMode::Bonnet {
            self.update_camera(None);
        }
        Ok(())
    }

    /// Current bonnet shot as `{ "eye": [...], "target": [...], "fovY": n }`.
    pub fn bonnet_camera(&self) -> String {
        cockpit_camera_json(&self.tuning.camera.bonnet)
    }

    /// Set the orbit/turntable camera around the stationary car. Yaw is
    /// unrestricted; pitch, distance and target height are clamped.
    pub fn set_orbit_camera(
        &mut self,
        yaw: f32,
        pitch: f32,
        distance: f32,
        target_height: f32,
    ) -> Result<(), JsValue> {
        let orbit = validate_orbit_camera(yaw, pitch, distance, target_height)
            .map_err(JsValue::from_str)?;
        self.orbit_camera = orbit;
        if self.camera_mode == CameraMode::Orbit {
            self.update_camera(None);
        }
        Ok(())
    }

    /// Current orbit camera as `{ "yaw": n, "pitch": n, "distance": n,
    /// "targetHeight": n }`.
    pub fn orbit_camera(&self) -> String {
        orbit_camera_json(&self.orbit_camera)
    }

    /// Car asset id, so the page can key per-car cockpit overrides.
    pub fn car_id(&self) -> String {
        self.car_id.clone()
    }

    /// XR cockpit reference for building per-eye world view matrices.
    ///
    /// Returns the car's world pose, the car-local cockpit shot, and the
    /// cockpit eye/target/up resolved into world space. `render_xr` treats the
    /// matrices it receives as scene-world to eye.
    pub fn xr_reference(&self) -> String {
        let (position, rotation) = self.visual_pose();
        xr_reference_json(
            position.to_array(),
            rotation.to_array(),
            &self.tuning.camera.cockpit,
            self.camera_mode.as_str(),
        )
    }

    pub fn set_particle_quality(&mut self, quality: &str) -> Result<(), JsValue> {
        let next = ParticleQuality::parse(quality)
            .ok_or_else(|| JsValue::from_str("expected high, low, or off"))?;
        if next == self.particle_quality {
            return Ok(());
        }
        self.particle_quality = next;
        self.refresh_particle_tuning();
        self.clear_particles();
        self.update_visuals();
        self.renderers.render()
    }

    /// Spawn a cheap, bounded car-to-car contact effect at a world point.
    ///
    /// A no-op when Tyre effects are off, the sample is not finite, the speed is
    /// negligible, or the active particle budget is exhausted. Reuses the
    /// existing particle system; no per-call system or unbounded allocation.
    pub fn contact_effect(&mut self, x: f32, y: f32, z: f32, speed: f32) {
        if self.particle_quality == ParticleQuality::Off || self.particle_tuning.max_active == 0 {
            return;
        }
        let Some((point, budget)) = contact_effect_sample(x, y, z, speed, self.particle_quality)
        else {
            return;
        };
        self.particles
            .spawn_contact(point, speed, budget, &self.particle_tuning);
    }

    pub fn tuning(&self) -> String {
        let values = serde_json::to_value(&self.tuning).unwrap_or(serde_json::Value::Null);
        let schema = serde_json::from_str(&TuningConfig::schema_json())
            .unwrap_or(serde_json::Value::Array(Vec::new()));
        serde_json::json!({ "values": values, "schema": schema }).to_string()
    }

    pub fn apply_tuning(&mut self, json: &str) -> Result<(), JsValue> {
        let patch: serde_json::Value = serde_json::from_str(json).map_err(js_error)?;
        let mut values = serde_json::to_value(&self.tuning).map_err(js_error)?;
        merge_json(&mut values, patch);
        let mut tuning: TuningConfig = serde_json::from_value(values).map_err(js_error)?;
        tuning.sanitize();
        self.tuning = tuning;
        self.renderers.set_shadow_tuning(&self.tuning.shadows);
        self.renderers
            .set_particle_render_tuning(&self.tuning.particles.render);
        self.renderers.set_terrain_tuning(&self.tuning.terrain);
        self.renderers.set_sky_tuning(&self.tuning.sky);
        self.apply_cockpit_glass_alpha();
        self.refresh_particle_tuning();
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    pub fn apply_physics_tuning(&mut self, json: &str) -> Result<(), JsValue> {
        let tuning: PhysicsTuning = serde_json::from_str(json).map_err(js_error)?;
        self.vehicle.set_physics_tuning(&tuning);
        self.vehicle.reset();
        for _ in 0..500 {
            self.vehicle.step(Controls::default());
        }
        self.previous_state = self.vehicle.state;
        self.accumulator = 0.0;
        self.last_time = None;
        self.last_camera_time = None;
        self.last_particle_time = None;
        self.particles.clear();
        self.set_brake_lights(0.0);
        self.set_reverse_lights(false);
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    pub fn reset_tuning(&mut self) -> Result<(), JsValue> {
        self.tuning = TuningConfig::default();
        self.renderers.set_shadow_tuning(&self.tuning.shadows);
        self.renderers
            .set_particle_render_tuning(&self.tuning.particles.render);
        self.renderers.set_terrain_tuning(&self.tuning.terrain);
        self.renderers.set_sky_tuning(&self.tuning.sky);
        self.apply_cockpit_glass_alpha();
        self.refresh_particle_tuning();
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    fn refresh_particle_tuning(&mut self) {
        self.particle_tuning =
            local_particles_tuning(&self.tuning.particles, self.particle_quality);
        self.remote_particle_tuning =
            remote_particles_tuning(&self.tuning.particles, self.particle_quality);
    }

    fn clear_particles(&mut self) {
        self.last_particle_time = None;
        self.particles.clear();
        for particles in &mut self.remote_particles {
            particles.clear();
        }
        self.particle_instances.clear();
        self.renderers.set_particles(&[]);
    }

    fn write_initial_pose(&mut self) -> Result<(), JsValue> {
        self.update_visuals();
        self.update_camera(None);
        self.renderers.render()
    }

    fn update_visuals(&mut self) {
        let state = &self.vehicle.state;
        let (position, rotation) = self.visual_pose();
        let car_world = Mat4::from_rotation_translation(rotation, position);
        let full_track_dynamic = self.tuning.shadows.full_track
            && self.renderers.environment_shadow_mode() == EnvironmentShadowMode::High;
        let (focus, extent) = if full_track_dynamic {
            (self.track_shadow_center, self.track_shadow_half)
        } else {
            let focus = if self.renderers.car_shadow_separate() {
                Vec3::from_array(
                    self.renderers
                        .car_shadow_focus((position + Vec3::Y * 0.5).to_array()),
                )
            } else {
                position + rotation * Vec3::NEG_Z * 8.0 + Vec3::Y * 0.5
            };
            (focus, self.tuning.shadows.drive_extent)
        };
        self.renderers.set_shadow_focus(focus.to_array(), extent);
        set_rig_body_model(&mut self.renderers, &self.rigs[self.local_slot], car_world);
        if let Some(index) = self.rigs[self.local_slot].dashboard_mesh_index {
            self.renderers.set_mesh_model(
                index,
                car_world * self.rigs[self.local_slot].dashboard_local,
            );
        }
        let speed_offset = Mat4::from_translation(Vec3::from_array(self.cockpit_dial_offsets[0]));
        let rpm_offset = Mat4::from_translation(Vec3::from_array(self.cockpit_dial_offsets[1]));
        let gear_offset = Mat4::from_translation(Vec3::from_array(self.cockpit_dial_offsets[2]));
        for cover in &self.rigs[self.local_slot].cockpit_covers {
            let offset = match cover.source {
                CockpitNeedleSource::Speed => speed_offset,
                CockpitNeedleSource::Rpm => rpm_offset,
                CockpitNeedleSource::Gear => gear_offset,
            };
            self.renderers.set_mesh_model(
                cover.mesh_index,
                car_world * self.rigs[self.local_slot].dashboard_local * offset,
            );
        }
        if let Some(index) = self.rigs[self.local_slot].speedometer_face_mesh_index {
            self.renderers.set_mesh_model(
                index,
                car_world * self.rigs[self.local_slot].dashboard_local * speed_offset,
            );
        }
        if let Some(index) = self.rigs[self.local_slot].rpm_face_mesh_index {
            self.renderers.set_mesh_model(
                index,
                car_world * self.rigs[self.local_slot].dashboard_local * rpm_offset,
            );
        }
        let speed_kph = state.velocity.length() * 3.6;
        let gear_fraction = ((state.gear.max(1) - 1) as f32 / 5.0).clamp(0.0, 1.0);
        for needle in &self.rigs[self.local_slot].cockpit_needles {
            let fraction = match needle.source {
                CockpitNeedleSource::Speed => (speed_kph / 330.0).clamp(0.0, 1.0),
                CockpitNeedleSource::Rpm => (state.engine_rpm / 10_000.0).clamp(0.0, 1.0),
                CockpitNeedleSource::Gear => gear_fraction,
            };
            let start = 135.0_f32.to_radians();
            let sweep = 270.0_f32.to_radians();
            let angle = start - fraction * sweep;
            let offset = match needle.source {
                CockpitNeedleSource::Speed => speed_offset,
                CockpitNeedleSource::Rpm => rpm_offset,
                CockpitNeedleSource::Gear => gear_offset,
            };
            let model = car_world
                * self.rigs[self.local_slot].dashboard_local
                * offset
                * Mat4::from_translation(needle.center)
                * Mat4::from_rotation_z(angle);
            self.renderers.set_mesh_model(needle.mesh_index, model);
        }
        for segment in &self.rigs[self.local_slot].gear_segments {
            let model = car_world
                * self.rigs[self.local_slot].dashboard_local
                * gear_offset
                * Mat4::from_translation(segment.center);
            self.renderers.set_mesh_model(segment.mesh_index, model);
            self.renderers.set_mesh_visible(
                segment.mesh_index,
                self.camera_mode == CameraMode::Cockpit && state.gear == segment.gear,
            );
        }
        if let Some(index) = self.rigs[self.local_slot].glass_mesh_index {
            self.renderers
                .set_mesh_model(index, car_world * self.rigs[self.local_slot].body_local);
        }
        if let Some(index) = self.rigs[self.local_slot].brake_light_mesh_index {
            self.renderers
                .set_mesh_model(index, car_world * self.rigs[self.local_slot].body_local);
        }
        if let Some(index) = self.rigs[self.local_slot].reverse_light_mesh_index {
            self.renderers
                .set_mesh_model(index, car_world * self.rigs[self.local_slot].body_local);
        }
        set_rig_wheel_models(
            &mut self.renderers,
            &self.rigs[self.local_slot],
            car_world,
            state,
        );
        let steer = state
            .wheels
            .first()
            .map(|wheel| wheel.steer_angle)
            .unwrap_or(0.0);
        if let Some((index, model)) =
            steering_wheel_model(car_world, &self.rigs[self.local_slot], steer)
        {
            self.renderers.set_mesh_model(index, model);
        }
        if let Some(index) = self.rigs[self.local_slot].decal_mesh_index {
            let mut contact_count = 0.0f32;
            let mut contact = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            for wheel in &state.wheels {
                if wheel.contact {
                    contact += wheel.contact_point;
                    normal += wheel.contact_normal;
                    contact_count += 1.0;
                }
            }
            let base = if contact_count > 0.0 {
                contact / contact_count
            } else {
                position
            };
            let normal = if normal.length_squared() > 0.001 {
                normal.normalize()
            } else {
                Vec3::Y
            };
            let light = Vec3::from_array(self.renderers.sun_direction());
            let forward = rotation * Vec3::NEG_Z;
            let yaw = shadow_decal_yaw(forward);
            self.renderers.set_shadow_decal(
                index,
                base.to_array(),
                normal.to_array(),
                yaw,
                self.rigs[self.local_slot].decal_width,
                self.rigs[self.local_slot].decal_length,
                light.to_array(),
                0.7,
            );
        }

        let now = performance_now();
        let particle_dt = self
            .last_particle_time
            .map(|last| ((now - last) / 1000.0) as f32)
            .unwrap_or(0.0);
        self.last_particle_time = Some(now);
        if self.particle_quality == ParticleQuality::Off {
            self.particles.clear();
            for particles in &mut self.remote_particles {
                particles.clear();
            }
            self.particle_instances.clear();
            self.renderers.set_particles(&[]);
        } else {
            self.particles.update(
                particle_dt,
                car_world,
                state,
                &self.rigs[self.local_slot],
                &self.surface_names,
                &self.particle_tuning,
            );
            for slot in 0..self.rigs.len() {
                if slot == self.local_slot {
                    continue;
                }
                let Some(remote_state) = self.remote_states[slot] else {
                    self.remote_particles[slot].clear();
                    continue;
                };
                let remote_world =
                    Mat4::from_rotation_translation(remote_state.rotation, remote_state.position);
                self.remote_particles[slot].update(
                    particle_dt,
                    remote_world,
                    &remote_state,
                    &self.rigs[slot],
                    &self.surface_names,
                    &self.remote_particle_tuning,
                );
            }
            self.particle_instances.clear();
            self.particle_instances
                .extend_from_slice(self.particles.instances());
            for slot in 0..self.rigs.len() {
                if slot == self.local_slot {
                    continue;
                }
                self.particle_instances
                    .extend_from_slice(self.remote_particles[slot].instances());
            }
            self.renderers.set_particles(&self.particle_instances);
        }
        self.update_collision_debug();
        self.update_collision_fill();
    }

    fn update_camera(&mut self, dt: Option<f32>) {
        let (position, rotation) = self.camera_pose();
        self.renderers
            .set_depth_range(camera_depth_near(self.camera_mode), DRIVE_DEPTH_FAR);
        if self.camera_mode == CameraMode::Bonnet {
            let shot = &self.tuning.camera.bonnet;
            let eye = position + rotation * Vec3::from_array(shot.eye);
            let target = position + rotation * Vec3::from_array(shot.target);
            self.renderers.set_camera(Camera {
                eye: eye.to_array(),
                target: target.to_array(),
                fov_y: shot.fov_y,
            });
            self.renderers.set_grass_center_xz(eye.x, eye.z);
            return;
        }
        if self.camera_mode == CameraMode::Cockpit {
            let shot = &self.tuning.camera.cockpit;
            let eye = position + rotation * Vec3::from_array(shot.eye);
            let target = position + rotation * Vec3::from_array(shot.target);
            self.renderers.set_camera(Camera {
                eye: eye.to_array(),
                target: target.to_array(),
                fov_y: shot.fov_y,
            });
            self.renderers.set_grass_center_xz(eye.x, eye.z);
            return;
        }
        if self.camera_mode == CameraMode::Orbit {
            let camera = orbit_camera_pose(position, &self.orbit_camera);
            self.renderers.set_camera(camera);
            self.renderers
                .set_grass_center_xz(camera.eye[0], camera.eye[2]);
            return;
        }
        if self.camera_mode == CameraMode::Isometric {
            let tuning = &self.tuning.camera.isometric;
            let focus = position + Vec3::Y * tuning.focus_height;
            let aspect = self.renderers.aspect();
            let fit = (1.0 / aspect.max(tuning.fit_aspect_floor))
                .powf(tuning.fit_power)
                .clamp(tuning.fit_min, tuning.fit_max);
            let offset = Vec3::from_array(tuning.offset) * fit;
            let eye = focus + offset;
            self.renderers.set_camera(Camera {
                eye: eye.to_array(),
                target: focus.to_array(),
                fov_y: tuning.fov_y,
            });
            self.renderers.set_grass_center_xz(eye.x, eye.z);
            return;
        }

        let tuning = self.tuning.camera.chase;
        let pose = match dt {
            Some(dt) if dt > 0.0 => self.chase.update(position, rotation, dt, &tuning),
            _ => {
                self.chase.snap(position, rotation);
                self.chase.pose(position, rotation, &tuning)
            }
        };
        let aspect = self.renderers.aspect();
        let range = (tuning.aspect_far - tuning.aspect_near).max(0.0001);
        let landscape = ((aspect - tuning.aspect_near) / range).clamp(0.0, 1.0);
        let back = tuning.back_near + (tuning.back_far - tuning.back_near) * landscape;
        let height = tuning.height_near + (tuning.height_far - tuning.height_near) * landscape;
        let look_ahead = tuning.look_near + (tuning.look_far - tuning.look_near) * landscape;
        let eye =
            pose.anchor + pose.eye_rotation * Vec3::new(0.0, height, back) + pose.shake_offset;
        let target = position + rotation * Vec3::new(0.0, tuning.target_height, look_ahead);
        self.renderers.set_camera(Camera {
            eye: [eye.x, eye.y.max(tuning.min_eye_y), eye.z],
            target: [target.x, target.y, target.z],
            fov_y: tuning.fov_y,
        });
        self.renderers.set_grass_center_xz(eye.x, eye.z);
    }

    fn camera_pose(&self) -> (Vec3, Quat) {
        resolve_camera_pose(
            self.visual_pose(),
            self.spectator_slot,
            self.local_slot,
            &self.remote_states,
        )
    }

    fn visual_pose(&self) -> (Vec3, Quat) {
        // With no main-thread clock running, previous_state holds the pose to
        // display: the raw remote pose for bonnet/cockpit, or the smoothed
        // player pose for chase/isometric on the worker path.
        if self.last_time.is_none() {
            return (self.previous_state.position, self.previous_state.rotation);
        }
        let alpha = (self.accumulator / FIXED_DT).clamp(0.0, 1.0);
        let position = self
            .previous_state
            .position
            .lerp(self.vehicle.state.position, alpha);
        let rotation = self
            .previous_state
            .rotation
            .slerp(self.vehicle.state.rotation, alpha)
            .normalize();
        (position, rotation)
    }
}

/// Externally-built XR renderer waiting to be attached to a [`DriveViewer`].
///
/// Produced by [`DriveViewer::prepare_xr`], which runs without borrowing an
/// existing viewer, so the flat viewer stays safe to query while the external
/// renderer builds. Pass it to [`DriveViewer::attach_xr`] to attach it.
#[cfg(feature = "xr-external")]
#[wasm_bindgen]
pub struct XrRenderer {
    renderer: renderer::Renderer,
}

/// T3d: external/XR presentation for the production Drive viewer.
///
/// `create_external` builds the same vehicle, scene, particles and race state as
/// [`DriveViewer::create`] but selects the external renderer. `render_xr` then
/// encodes the current scene into a caller-owned `XRWebGLLayer.framebuffer`, one
/// viewport per eye, without touching the surface path.
#[cfg(feature = "xr-external")]
#[wasm_bindgen]
impl DriveViewer {
    /// Build an external/XR Drive viewer. Same arguments as
    /// [`DriveViewer::create`].
    #[allow(clippy::too_many_arguments)]
    pub async fn create_external(
        canvas: web_sys::HtmlCanvasElement,
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
    ) -> Result<DriveViewer, JsValue> {
        Self::create_internal(
            canvas,
            None,
            track_pack_bytes,
            slot_car_packs,
            car_bay,
            tuning_json,
            remote_slots,
            car_paint,
            slot_paintable,
            true,
            false,
            false,
        )
        .await
    }

    /// Build only the external/XR renderer, without borrowing a viewer.
    ///
    /// Static and async on purpose: a viewer created with [`DriveViewer::create`]
    /// boots flat-only, and the caller can start building the external renderer
    /// while continuing to query the flat viewer. No `&mut DriveViewer` borrow is
    /// held across the `Renderer::new_external` await, so wasm-bindgen never
    /// re-enters a mutably borrowed viewer.
    ///
    /// Parses the same packs and builds only the external `Scene`, leaving the
    /// flat renderer untouched. Feed the result to [`DriveViewer::attach_xr`].
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_xr(
        xr_canvas: web_sys::HtmlCanvasElement,
        track_pack_bytes: js_sys::Uint8Array,
        slot_car_packs: js_sys::Array,
        car_bay: Option<usize>,
        tuning_json: Option<String>,
        remote_slots: Option<usize>,
        car_paint: Option<usize>,
        slot_paintable: js_sys::Array,
    ) -> Result<XrRenderer, JsValue> {
        let data = DrivePackData::parse(
            track_pack_bytes,
            slot_car_packs,
            car_bay,
            tuning_json,
            remote_slots,
            car_paint,
            slot_paintable,
            false,
        )?;
        // Same parsed inputs and order as the flat scene, so mesh indices are
        // identical and the shared `CarRig`s drive both backends.
        let scene = data.build_scene()?;
        let collision_fill_mesh = mesh_index_by_name(&scene, COLLISION_FILL_MESH_NAME);
        let gpu = data.tuning.gpu.clone();
        let xr_width = xr_canvas.width().max(1);
        let xr_height = xr_canvas.height().max(1);
        let mut renderer =
            renderer::Renderer::new_external(xr_canvas, xr_width, xr_height, scene, &gpu).await?;
        if let Some(index) = collision_fill_mesh {
            renderer.set_mesh_visible(index, false);
        }
        Ok(XrRenderer { renderer })
    }

    /// Attach a previously prepared [`XrRenderer`] to this viewer.
    ///
    /// Synchronous: it moves the external renderer in, turns off the XR
    /// outline/line passes and syncs the viewer's current state. Errors if an
    /// external renderer is already attached.
    pub fn attach_xr(&mut self, xr: XrRenderer) -> Result<(), JsValue> {
        if self.renderers.has_external() {
            return Err(JsValue::from_str("external renderer is already attached"));
        }
        self.renderers.attach_external(xr.renderer)?;
        // Match the dual viewer's XR presentation: no outline/toon and no
        // static debug line geometry on the external backend. The flat path
        // keeps its own settings.
        self.renderers.set_external_outline_enabled(false);
        self.renderers.set_external_lines_visible(false);
        self.sync_external_renderer();
        Ok(())
    }

    /// Copy the current viewer state into a freshly attached external renderer
    /// using the existing fan-out methods.
    ///
    /// Dial face/gear textures are page-owned and are re-uploaded by the web
    /// layer after `attach_xr`; this only mirrors the viewer's own state.
    fn sync_external_renderer(&mut self) {
        self.renderers.set_shadow_tuning(&self.tuning.shadows);
        self.renderers
            .set_particle_render_tuning(&self.tuning.particles.render);
        let terrain = self.renderers.terrain_tuning();
        self.renderers.set_terrain_tuning(&terrain);
        let sky = self.renderers.sky_tuning();
        self.renderers.set_sky_tuning(&sky);

        let shadows = self.renderers.shadows_enabled();
        self.renderers.set_shadows_enabled(shadows);
        let car_shadow = self.renderers.car_shadow_mode();
        self.renderers.set_car_shadow_mode(car_shadow, true);
        let environment_shadow = self.renderers.environment_shadow_mode();
        self.renderers
            .set_environment_shadow_mode(environment_shadow);

        let grass_shader = self.renderers.grass_shader_enabled();
        self.renderers.set_grass_shader_enabled(grass_shader);
        let grass_texture = self.renderers.grass_texture_enabled();
        self.renderers.set_grass_texture_enabled(grass_texture);
        let grass_density = self.renderers.grass_density();
        self.renderers.set_grass_density(grass_density);
        let grass_distance = self.renderers.grass_distance();
        self.renderers.set_grass_distance(grass_distance);

        let msaa = self.renderers.msaa_samples();
        let _ = self.renderers.set_msaa_samples(msaa);

        let hours = self.renderers.time_of_day();
        let _ = self.renderers.set_time_of_day(hours);

        let ground_y = self
            .vehicle
            .state
            .wheels
            .iter()
            .filter(|wheel| wheel.contact)
            .map(|wheel| wheel.contact_point.y)
            .fold(f32::INFINITY, f32::min);
        let ground_y = if ground_y.is_finite() {
            ground_y
        } else {
            self.vehicle.state.position.y
        };
        let baked_half_extent = if self.tuning.gpu.baked_half_extent > 0.0 {
            self.tuning
                .gpu
                .baked_half_extent
                .clamp(10.0, self.track_shadow_half.max(10.0))
        } else {
            self.track_shadow_half
        };
        self.renderers.set_baked_region(
            self.track_shadow_center.to_array(),
            baked_half_extent,
            ground_y,
        );

        set_tree_visibility(
            &mut self.renderers,
            &self.tree_high_meshes,
            &self.tree_low_meshes,
            &self.tree_card_meshes,
            self.tree_detail,
        );
        if let Some(index) = self.racing_line_mesh {
            self.renderers
                .set_mesh_visible(index, self.racing_line_visible);
        }

        // Models, dial offsets, decals, particles and collision-debug line
        // geometry all flow through the existing update path.
        self.update_visuals();
        self.renderers
            .set_debug_lines_visible(self.collision_overlay.wireframe);

        // Local car body/cockpit visibility and light state.
        let body_visible = self.body_visible;
        self.set_body_visible(body_visible);
        self.apply_cockpit_glass_alpha();
        self.update_dashboard_visibility();
        let brake_index = self.rigs[self.local_slot].brake_light_mesh_index;
        if let Some(index) = brake_index {
            self.renderers.set_mesh_emissive(
                index,
                if self.brake_lights_on {
                    [5.0, 0.12, 0.02]
                } else {
                    [0.0; 3]
                },
            );
        }
        let reverse_index = self.rigs[self.local_slot].reverse_light_mesh_index;
        if let Some(index) = reverse_index {
            self.renderers.set_mesh_emissive(
                index,
                if self.reverse_lights_on {
                    [3.5, 3.5, 3.5]
                } else {
                    [0.0; 3]
                },
            );
        }

        // Remote/AI rig visibility and the last received poses.
        let cockpit = self.camera_mode == CameraMode::Cockpit;
        for slot in 0..self.rigs.len() {
            if slot == self.local_slot {
                continue;
            }
            let visible = self.remote_visible.get(slot).copied().unwrap_or(false);
            set_rig_exterior_visible(&mut self.renderers, &self.rigs[slot], visible);
            if visible {
                if let Some(state) = self.remote_states[slot] {
                    update_remote_rig(&mut self.renderers, &self.rigs[slot], &state, 0.0, cockpit);
                }
            }
        }

        self.update_camera(None);
    }

    /// Render the current Drive scene into `framebuffer` for the supplied eyes.
    ///
    /// `viewports` is `[x, y, width, height]` per eye, `projections` is a
    /// column-major `projectionMatrix` per eye, and `view_matrices` is a
    /// column-major scene-world -> eye matrix per eye (built by the page from
    /// [`DriveViewer::xr_reference`]). Grass follows the viewer's grass-shader
    /// setting; the outline/toon pass stays off for XR. The returned string is
    /// the compact [`renderer::Renderer::external_state`].
    pub fn render_xr(
        &mut self,
        framebuffer: web_sys::WebGlFramebuffer,
        width: u32,
        height: u32,
        viewports: &[f32],
        projections: &[f32],
        view_matrices: &[f32],
    ) -> Result<String, JsValue> {
        if !self.renderers.external_mode() {
            return Err(JsValue::from_str(
                "render_xr requires an external renderer (create_external or create_dual)",
            ));
        }
        if width == 0 || height == 0 {
            return Err(JsValue::from_str("external target has zero size"));
        }
        let view_count = viewports.len() / 4;
        if view_count == 0 {
            return Err(JsValue::from_str("no eye viewports supplied"));
        }
        let view_count = view_count.min(crate::external::MAX_EXTERNAL_VIEWS);
        if projections.len() < view_count * 16 || view_matrices.len() < view_count * 16 {
            return Err(JsValue::from_str("eye matrices are too short"));
        }

        // XR presentation: the outline/toon pass is off. Grass follows the
        // renderer's grass-shader setting. Only the external renderer is
        // mutated, so the flat path keeps its outline when this viewer owns
        // both backends.
        self.renderers.set_external_outline_enabled(false);

        let mut views = Vec::with_capacity(view_count);
        for index in 0..view_count {
            let viewport = [
                viewports[index * 4],
                viewports[index * 4 + 1],
                viewports[index * 4 + 2],
                viewports[index * 4 + 3],
            ];
            let view =
                crate::external::mat4_from_slice(&view_matrices[index * 16..index * 16 + 16]);
            let projection =
                crate::external::mat4_from_slice(&projections[index * 16..index * 16 + 16]);
            let camera_world = view.inverse();
            let eye = camera_world.col(3).truncate();
            let right = camera_world.col(0).truncate();
            let up = camera_world.col(1).truncate();
            // wgpu's GLES backend applies naga's ADJUST_COORDINATE_SPACE Y flip
            // to every target; a WebGL framebuffer already uses GL's bottom-left
            // origin, so cancel it (same as the T3c ExternalViewer).
            let flip_y = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
            let view_proj = flip_y * projection * view;
            views.push(ExternalView {
                viewport,
                view_proj: view_proj.to_cols_array_2d(),
                eye: eye.to_array(),
                right: right.to_array(),
                up: up.to_array(),
            });
        }

        // T3e spike-only: anchor the 2D overlay to the car/cockpit, not the
        // headset. The page uploads the canvas texture separately, only when it
        // changes; this transform is cheap and updated per XR frame.
        let (car_position, car_rotation) = self.visual_pose();
        let anchor = self
            .xr_overlay_anchor
            .map(Vec3::from_array)
            .unwrap_or_else(|| default_xr_overlay_anchor(&self.tuning.camera.cockpit));
        let panel = self.xr_overlay_panel;
        let overlay_model = Mat4::from_translation(car_position)
            * Mat4::from_quat(car_rotation)
            * Mat4::from_translation(anchor)
            * Mat4::from_scale(Vec3::new(panel[0], panel[1], 1.0));
        self.renderers.set_xr_overlay_transform(overlay_model);

        crate::external::ExternalTarget::ensure(
            &mut self.xr_target,
            self.renderers.device(),
            &framebuffer,
            width,
            height,
        )?;
        let target = self
            .xr_target
            .as_ref()
            .ok_or_else(|| JsValue::from_str("external target is missing"))?;
        // `render_external` gates grass on `grass_shader_enabled`, so passing
        // true lets the viewer's grass setting decide whether grass draws.
        self.renderers
            .render_external(target.view(), width, height, &views, true)?;
        Ok(self.renderers.external_state())
    }

    /// T3e spike-only: upload the page-composed cockpit overlay canvas.
    ///
    /// `rgba` is width * height * 4 bytes from the page's 2D canvas. The page
    /// calls this only when the canvas changes; the external renderer keeps the
    /// last upload. The flat renderer ignores it.
    pub fn set_xr_overlay_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), JsValue> {
        self.renderers.set_xr_overlay_texture(width, height, rgba)
    }

    /// T3e spike-only: show or hide the cockpit overlay in the XR pass.
    pub fn set_xr_overlay_visible(&mut self, visible: bool) {
        self.renderers.set_xr_overlay_visible(visible);
    }

    /// T3e spike-only: place the overlay with a car-local anchor and panel size
    /// (metres). The default sits just in front of and below the cockpit eye,
    /// facing the driver.
    pub fn set_xr_overlay_anchor(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        width: f32,
        height: f32,
    ) -> Result<(), JsValue> {
        if ![x, y, z, width, height]
            .iter()
            .all(|value| value.is_finite())
            || width <= 0.0
            || height <= 0.0
        {
            return Err(JsValue::from_str(
                "overlay anchor/size must be finite and positive",
            ));
        }
        self.xr_overlay_anchor = Some([x, y, z]);
        self.xr_overlay_panel = [width, height];
        Ok(())
    }

    /// Whether this viewer was built for external/XR presentation.
    pub fn external_mode(&self) -> bool {
        self.renderers.external_mode()
    }

    /// Last external render state without rendering a new frame.
    pub fn xr_state(&self) -> String {
        self.renderers.external_state()
    }
}

fn validate_camera_shot(
    eye: &[f32],
    target: &[f32],
    fov_y: f32,
    label: &str,
) -> Result<CameraShot, String> {
    if eye.len() < 3 || target.len() < 3 {
        return Err(format!("{label} eye/target need three values"));
    }
    let eye = [eye[0], eye[1], eye[2]];
    let target = [target[0], target[1], target[2]];
    if !eye
        .iter()
        .chain(target.iter())
        .all(|value| value.is_finite())
        || !fov_y.is_finite()
    {
        return Err(format!("{label} camera values must be finite"));
    }
    Ok(CameraShot {
        eye,
        target,
        fov_y: fov_y.clamp(0.1, 3.0),
    })
}

fn validate_collision_box(
    half_width: f32,
    half_length: f32,
    center_x: f32,
    center_z: f32,
) -> Result<CollisionBox, &'static str> {
    if ![half_width, half_length, center_x, center_z]
        .iter()
        .all(|value| value.is_finite())
    {
        return Err("collision box values must be finite");
    }
    if half_width <= 0.0 || half_length <= 0.0 {
        return Err("collision box half extents must be positive");
    }
    Ok(CollisionBox {
        half_width,
        half_length,
        center_x,
        center_z,
    })
}

fn collision_box_json(collision_box: &CollisionBox) -> String {
    serde_json::json!({
        "halfWidth": collision_box.half_width,
        "halfLength": collision_box.half_length,
        "centerX": collision_box.center_x,
        "centerZ": collision_box.center_z,
    })
    .to_string()
}

fn collision_overlay_json(wireframe: bool, fill: bool, fill_alpha: f32) -> String {
    serde_json::json!({
        "wireframe": wireframe,
        "fill": fill,
        "fillAlpha": fill_alpha,
    })
    .to_string()
}

fn validate_steering_wheel(
    position: &[f32],
    rotation_deg: &[f32],
    scale: f32,
) -> Result<SteeringWheelPlacement, &'static str> {
    if position.len() != 3 {
        return Err("steering wheel position needs three values");
    }
    if rotation_deg.len() != 3 {
        return Err("steering wheel rotation needs three values");
    }
    if !position
        .iter()
        .chain(rotation_deg.iter())
        .all(|value| value.is_finite())
        || !scale.is_finite()
    {
        return Err("steering wheel values must be finite");
    }
    if scale <= 0.0 {
        return Err("steering wheel scale must be positive");
    }
    Ok(SteeringWheelPlacement {
        position: [position[0], position[1], position[2]],
        rotation_deg: [rotation_deg[0], rotation_deg[1], rotation_deg[2]],
        scale,
    })
}

fn steering_wheel_json(placement: SteeringWheelPlacement) -> String {
    serde_json::json!({
        "position": placement.position,
        "rotationDeg": placement.rotation_deg,
        "scale": placement.scale,
    })
    .to_string()
}

fn set_rig_steering_wheel(rig: &mut CarRig, placement: SteeringWheelPlacement) {
    rig.steering_placement = placement;
    rig.steering_local = placement.matrix();
}

fn car_calibration_json(calibration: &Option<CarCalibration>) -> String {
    serde_json::to_string(calibration).unwrap_or_else(|_| String::from("null"))
}

/// JSON for the current cockpit shot (car-local eye/target and vertical FOV).
fn cockpit_camera_json(shot: &CameraShot) -> String {
    serde_json::json!({
        "eye": shot.eye,
        "target": shot.target,
        "fovY": shot.fov_y,
    })
    .to_string()
}

/// XR cockpit reference: the car's world pose plus the car-local cockpit shot,
/// and the cockpit eye/target/up resolved into world space. The web page builds
/// per-eye world view matrices from this and passes them to
/// [`DriveViewer::render_xr`].
fn xr_reference_json(
    position: [f32; 3],
    rotation: [f32; 4],
    shot: &CameraShot,
    camera_mode: &str,
) -> String {
    let position = Vec3::from_array(position);
    let rotation = Quat::from_array(rotation);
    let eye = position + rotation * Vec3::from_array(shot.eye);
    let target = position + rotation * Vec3::from_array(shot.target);
    let up = rotation * Vec3::Y;
    serde_json::json!({
        "cameraMode": camera_mode,
        "car": {
            "position": position.to_array(),
            "rotation": rotation.to_array(),
        },
        "cockpit": {
            "eye": shot.eye,
            "target": shot.target,
            "fovY": shot.fov_y,
        },
        "world": {
            "eye": eye.to_array(),
            "target": target.to_array(),
            "up": up.to_array(),
        },
    })
    .to_string()
}

/// T3e spike-only: default car-local overlay anchor just in front of the
/// cockpit eye and below the road sight line. Uses the cockpit shot so a
/// calibrated eye still gets a sensible default.
#[cfg(feature = "xr-external")]
fn default_xr_overlay_anchor(shot: &CameraShot) -> Vec3 {
    let eye = Vec3::from_array(shot.eye);
    let target = Vec3::from_array(shot.target);
    let forward = (target - eye).normalize_or_zero();
    let forward = if forward.length_squared() < 1e-6 {
        Vec3::NEG_Z
    } else {
        forward
    };
    eye + forward * 0.85 - Vec3::Y * 0.18
}

/// Picks the camera pose, preferring a valid spectator remote rig.
fn resolve_camera_pose(
    local: (Vec3, Quat),
    spectator_slot: Option<usize>,
    local_slot: usize,
    remote_states: &[Option<VehicleState>],
) -> (Vec3, Quat) {
    spectator_pose(spectator_slot, local_slot, remote_states).unwrap_or(local)
}

fn spectator_pose(
    spectator_slot: Option<usize>,
    local_slot: usize,
    remote_states: &[Option<VehicleState>],
) -> Option<(Vec3, Quat)> {
    let slot = spectator_slot?;
    if slot == local_slot {
        return None;
    }
    let state = remote_states.get(slot).copied().flatten()?;
    let rotation = if state.rotation.length_squared() > 1e-8 {
        state.rotation.normalize()
    } else {
        Quat::IDENTITY
    };
    Some((state.position, rotation))
}

fn spawn_rotation(spawn: &SpawnPoint) -> Quat {
    let rotation = Quat::from_xyzw(
        spawn.rotation_xyzw[0],
        spawn.rotation_xyzw[1],
        spawn.rotation_xyzw[2],
        spawn.rotation_xyzw[3],
    );
    if rotation.length_squared() > 1e-8 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}

/// Projects a grid spawn onto the clamped race grid, oriented to the layout
/// tangent (TD-0021 workaround).
///
/// Uses [`RaceTracker::grid_spawn`] so the local car shares the worker's
/// lateral clamp and heading. Falls back to the reversed slot rotation when the
/// layout has no usable sample.
fn oriented_race_spawn(tracker: &RaceTracker, base: &SpawnPoint) -> SpawnPoint {
    let mut spawn = base.clone();
    match tracker.grid_spawn(&spawn) {
        Some((position, tangent)) => {
            spawn.position = position.to_array();
            let yaw = (-tangent.x).atan2(-tangent.z);
            spawn.rotation_xyzw = Quat::from_rotation_y(yaw).to_array();
        }
        None => {
            let rotation = spawn_rotation(&spawn);
            spawn.rotation_xyzw =
                (Quat::from_rotation_y(std::f32::consts::PI) * rotation).to_array();
        }
    }
    spawn
}

/// How a requested start-grid slot resolves against the track metadata.
enum StartSlot<'a> {
    /// The track has a start grid and the slot is in range.
    Place(&'a SpawnPoint),
    /// The track has no start grid, so the caller uses the garage bays.
    Fallback,
    /// The track has a start grid but the slot is out of range.
    Invalid,
}

fn resolve_start_slot(start_grid: &[SpawnPoint], slot: usize) -> StartSlot<'_> {
    if start_grid.is_empty() {
        StartSlot::Fallback
    } else {
        start_grid
            .get(slot)
            .map_or(StartSlot::Invalid, StartSlot::Place)
    }
}

/// Places a car on an authored start-grid spawn without race projection.
fn place_vehicle_on_standard_grid(vehicle: &mut Vehicle, spawn: &SpawnPoint) {
    vehicle.set_spawn(spawn);
    for _ in 0..500 {
        vehicle.step(Controls::default());
    }
}

fn place_vehicle_on_race_grid(vehicle: &mut Vehicle, tracker: &mut RaceTracker, grid: &SpawnPoint) {
    let spawn = oriented_race_spawn(tracker, grid);
    place_vehicle_on_standard_grid(vehicle, &spawn);
    tracker.arm_grid_start();
    tracker.update(vehicle.state.position, vehicle.state.tick);
}

fn percentile(values: &[f32], fraction: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let index = ((values.len() - 1) as f32 * fraction).round() as usize;
    values[index.min(values.len() - 1)]
}

fn race_state_value(tracker: Option<&RaceTracker>) -> serde_json::Value {
    match tracker {
        None => serde_json::json!({ "available": false }),
        Some(tracker) => {
            let state = tracker.state();
            serde_json::json!({
                "available": true,
                "lap": state.lap,
                "sector": state.sector,
                "progress": state.progress,
                "distance_m": state.distance_m,
                "wrong_way": state.wrong_way,
                "started": state.started,
                "current_lap_time": state.current_lap_time,
                "last_lap_time": state.last_lap_time,
                "best_lap_time": state.best_lap_time,
            })
        }
    }
}

fn race_state_json(tracker: Option<&RaceTracker>) -> String {
    race_state_value(tracker).to_string()
}

fn race_view_json(race: Option<&RaceData>) -> String {
    match race {
        None => String::from("{\"available\":false}"),
        Some(race) => serde_json::json!({
            "available": true,
            "version": race.version,
            "layout": race.layout,
            "start_finish": race.start_finish,
            "sectors": race.sectors,
        })
        .to_string(),
    }
}

fn hex_source_hash(hash: &[u8; 32]) -> String {
    use std::fmt::Write as _;

    let mut hex = String::with_capacity(hash.len() * 2);
    for byte in hash {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn performance_now() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map(|performance| performance.now())
        .unwrap_or(0.0)
}

/// Wall-clock delta between two camera frames, clamped to a sane step.
///
/// Returns `0.0` on the first frame so the camera snaps instead of lagging or
/// shaking in response to an unknown elapsed time.
fn camera_step_dt(last: Option<f64>, now: f64) -> f32 {
    last.map(|last| ((now - last) as f32).clamp(0.0, 0.05))
        .unwrap_or(0.0)
}

/// T3c spike: wasm wrapper that renders the full production `sim-render` scene
/// into an externally-owned `WebGLFramebuffer` (including
/// `XRWebGLLayer.framebuffer`) through the T3a external-framebuffer seam.
///
/// The feature is off by default and is only built by the standalone
/// `web/wgpu-gl-xr-probe` workspace, which supplies the patched
/// `wgpu-hal::gles::Device::texture_from_raw_framebuffer` constructor through
/// its own `[patch.crates-io]`. The normal root `sim-render` build never sees
/// this module.
#[cfg(feature = "xr-external")]
mod external_xr {
    use super::*;
    use crate::external::{mat4_from_slice, ExternalTarget, MAX_EXTERNAL_VIEWS};
    use crate::renderer::{ExternalView, Renderer};
    use crate::scene::Scene;
    use crate::tuning::{CameraTuning, GpuTuning};
    use glam::{Mat4, Vec3};
    /// Production car origin in XR local-floor space. Placing the car ahead of
    /// the local-floor origin puts it in view for a user standing at recentre.
    const XR_CAR_DISTANCE: f32 = 6.0;
    /// Flat-preview eye/look heights, in the same local-floor space as the XR
    /// head pose so the preview and a headset see the same framing.
    const XR_EYE_HEIGHT: f32 = 1.4;
    const XR_LOOK_HEIGHT: f32 = 1.0;
    const XR_FOV_Y: f32 = 1.0;
    /// Side mode places the car closer and to the left of the local-floor
    /// origin, so the standing eye at the origin looks along its right flank
    /// from 2.2 m out. Expressing the requested right-eye offset on the car
    /// keeps the flat self-test and the XR local-floor camera in agreement.
    const XR_SIDE_CAR_X: f32 = -2.2;
    const XR_SIDE_CAR_Z: f32 = -3.3;
    const XR_SIDE_LOOK_HEIGHT: f32 = 0.75;

    #[derive(Clone, Copy)]
    struct FlatCamera {
        eye: [f32; 3],
        target: [f32; 3],
        fov_y: f32,
    }

    /// Presentation camera presets for the external/VR viewer. All presets use
    /// the same rigid scene world -> XR local-floor transform, so the flat
    /// self-test and the headset see the same framing.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ViewMode {
        Chase,
        Side,
        Cockpit,
        Bonnet,
    }

    impl ViewMode {
        fn parse(mode: &str) -> Option<Self> {
            if mode.eq_ignore_ascii_case("chase") {
                Some(Self::Chase)
            } else if mode.eq_ignore_ascii_case("side") {
                Some(Self::Side)
            } else if mode.eq_ignore_ascii_case("cockpit") {
                Some(Self::Cockpit)
            } else if mode.eq_ignore_ascii_case("bonnet") {
                Some(Self::Bonnet)
            } else {
                None
            }
        }

        fn as_str(self) -> &'static str {
            match self {
                Self::Chase => "chase",
                Self::Side => "side",
                Self::Cockpit => "cockpit",
                Self::Bonnet => "bonnet",
            }
        }
    }

    /// Build the rigid scene world -> local-floor transform that puts the car
    /// origin at `car_origin` with its forward axis on local-floor -Z.
    fn car_scene_transform(car_world: Mat4, car_origin: Vec3) -> Mat4 {
        let (_, car_rotation, car_translation) = car_world.to_scale_rotation_translation();
        Mat4::from_translation(car_origin)
            * Mat4::from_quat(car_rotation.inverse())
            * Mat4::from_translation(-car_translation)
    }

    /// Per-mode car placement plus the flat local-floor camera.
    fn mode_framing(mode: ViewMode, car_world: Mat4) -> (Mat4, FlatCamera) {
        match mode {
            ViewMode::Chase => {
                let car_origin = Vec3::new(0.0, 0.0, -XR_CAR_DISTANCE);
                (
                    car_scene_transform(car_world, car_origin),
                    FlatCamera {
                        eye: [0.0, XR_EYE_HEIGHT, 0.0],
                        target: [0.0, XR_LOOK_HEIGHT, -XR_CAR_DISTANCE],
                        fov_y: XR_FOV_Y,
                    },
                )
            }
            ViewMode::Side => {
                let car_origin = Vec3::new(XR_SIDE_CAR_X, 0.0, XR_SIDE_CAR_Z);
                (
                    car_scene_transform(car_world, car_origin),
                    FlatCamera {
                        eye: [0.0, XR_EYE_HEIGHT, 0.0],
                        target: [car_origin.x, XR_SIDE_LOOK_HEIGHT, car_origin.z],
                        fov_y: XR_FOV_Y,
                    },
                )
            }
            ViewMode::Cockpit => {
                let shot = CameraTuning::default().cockpit;
                (
                    car_scene_transform(car_world, Vec3::ZERO),
                    FlatCamera {
                        eye: shot.eye,
                        target: shot.target,
                        fov_y: shot.fov_y,
                    },
                )
            }
            ViewMode::Bonnet => {
                let shot = CameraTuning::default().bonnet;
                (
                    car_scene_transform(car_world, Vec3::ZERO),
                    FlatCamera {
                        eye: shot.eye,
                        target: shot.target,
                        fov_y: shot.fov_y,
                    },
                )
            }
        }
    }

    fn scene_camera_for(scene_transform: &Mat4, flat_camera: &FlatCamera) -> Camera {
        let inverse = scene_transform.inverse();
        Camera {
            eye: inverse
                .transform_point3(Vec3::from_array(flat_camera.eye))
                .to_array(),
            target: inverse
                .transform_point3(Vec3::from_array(flat_camera.target))
                .to_array(),
            fov_y: flat_camera.fov_y,
        }
    }

    /// Optional `?camera=chase|side|cockpit|bonnet` used by the headless checks
    /// (the page buttons call `set_camera_mode` directly).
    fn query_view_mode() -> Option<ViewMode> {
        let search = web_sys::window()?.location().search().ok()?;
        let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
        params
            .get("camera")
            .and_then(|value| ViewMode::parse(&value))
    }

    /// Production-scene renderer for a caller-owned external framebuffer.
    #[wasm_bindgen]
    pub struct ExternalViewer {
        renderer: Renderer,
        target: Option<ExternalTarget>,
        debug_info: String,
        /// Scene world -> XR local-floor. The production car sits at the spawn
        /// in scene space; this rigid transform brings it in front of the XR
        /// origin without rebuilding the scene.
        scene_transform: Mat4,
        flat_camera: FlatCamera,
        view_mode: ViewMode,
        car_world: Mat4,
        frames: u32,
    }

    #[wasm_bindgen]
    impl ExternalViewer {
        /// Parse the track + car packs, build the production Drive scene
        /// (`Scene::build_garage`) with the real car at the production spawn,
        /// and create the external renderer.
        ///
        /// The scene is brought into XR local-floor space through a rigid
        /// `scene_transform` selected by the initial camera preset (default
        /// chase: the car lands [`XR_CAR_DISTANCE`] metres ahead of the origin
        /// with its forward axis on world -Z). The flat self-test uses the same
        /// local-floor framing, so the preview and a headset agree.
        ///
        /// Grass shader, grass-texture substitution, and the outline/toon pass
        /// are disabled here; the page also passes `use_grass = false` on every
        /// external frame.
        pub async fn create(
            canvas: web_sys::HtmlCanvasElement,
            track_pack_bytes: js_sys::Uint8Array,
            car_pack_bytes: js_sys::Uint8Array,
            width: u32,
            height: u32,
        ) -> Result<ExternalViewer, JsValue> {
            let track_bytes = track_pack_bytes.to_vec();
            let track_pack = sim_asset::Pack::from_bytes(&track_bytes).map_err(js_error)?;
            if track_pack.kind() != sim_types::AssetKind::Track {
                return Err(JsValue::from_str("expected a track pack"));
            }
            let visual = track_pack.track_visual_owned().map_err(js_error)?;
            let metadata = track_pack.track_metadata_owned().map_err(js_error)?;
            let collision = track_pack.track_collision_owned().map_err(js_error)?;
            let manifest = track_pack.manifest().clone();
            drop(track_pack);

            let car_bytes = car_pack_bytes.to_vec();
            let car_data = parse_garage_pack(&car_bytes)?;
            let car = crate::garage::GarageCar {
                physics: &car_data.physics,
                visual: &car_data.visual,
                manifest: &car_data.manifest,
            };

            // Production Drive scene: the real track plus the real car parked
            // at the track spawn. No style-spike vegetation is built here.
            let scene = Scene::build_garage(
                &visual,
                &metadata,
                &collision,
                &manifest,
                std::slice::from_ref(&car),
                1,
                0,
                false,
                true,
                &[false],
                Some(&[0]),
            )
            .map_err(|error| JsValue::from_str(&error))?;

            // Mirror the production Drive setup before the scene moves into the
            // renderer. `Scene::build_garage` already placed the car at the
            // production spawn via `garage::car_transform`.
            let production_camera = scene.camera;
            let shadow_focus = production_camera.target;
            let (collision_center, region_half) = track_region(&collision, &metadata);
            let region_center = metadata
                .spawns
                .first()
                .map(|spawn| spawn.position)
                .unwrap_or(collision_center);
            let collider = TrackCollider::from_collision(&collision, &metadata);
            let ground_y = collider
                .raycast(
                    Vec3::new(region_center[0], region_center[1] + 100.0, region_center[2]),
                    Vec3::NEG_Y,
                    300.0,
                )
                .map(|hit| hit.point.y)
                .unwrap_or(region_center[1]);
            let (tree_high_meshes, tree_low_meshes, tree_card_meshes) = tree_mesh_indices(&scene);
            let racing_line_mesh = mesh_index_by_name(&scene, "racing_line");
            let debug_info = scene.debug_info.clone();

            // Map the production spawn into XR local-floor space. The car
            // forward axis (car_rotation * -Z) becomes world -Z and the car
            // origin lands `XR_CAR_DISTANCE` ahead of (0, floor, 0).
            let car_world = crate::garage::car_transform(&metadata)
                .map_err(|error| JsValue::from_str(&error))?;
            // `?camera=...` lets the headless checks exercise each preset; the
            // page buttons use `set_camera_mode` instead.
            let view_mode = query_view_mode().unwrap_or(ViewMode::Chase);
            let (scene_transform, flat_camera) = mode_framing(view_mode, car_world);
            let scene_camera = scene_camera_for(&scene_transform, &flat_camera);

            let mut renderer = Renderer::new_external(
                canvas,
                width.max(1),
                height.max(1),
                scene,
                &GpuTuning::default(),
            )
            .await?;
            renderer.set_lines_visible(false);
            // External/VR presentation: no outline/toon by default.
            renderer.set_outline_enabled(false);
            renderer.set_baked_region(collision_center, region_half, ground_y);
            renderer.set_shadow_focus(shadow_focus, TRACK_SHADOW_EXTENT);
            renderer.set_grass_center_xz(scene_camera.eye[0], scene_camera.eye[2]);
            renderer.set_camera(scene_camera);
            set_tree_visibility(
                &mut renderer,
                &tree_high_meshes,
                &tree_low_meshes,
                &tree_card_meshes,
                TreeDetail::High,
            );
            if let Some(index) = racing_line_mesh {
                // The production track draws the racing line by default; keep
                // it on to match the full Drive view.
                renderer.set_mesh_visible(index, true);
            }
            renderer.set_grass_shader_enabled(false);
            renderer.set_grass_texture_enabled(false);

            Ok(ExternalViewer {
                renderer,
                target: None,
                debug_info,
                scene_transform,
                flat_camera,
                view_mode,
                car_world,
                frames: 0,
            })
        }

        /// Render one stereo/XR frame into `framebuffer`.
        ///
        /// `viewports` is `[x, y, width, height]` per eye, `projections` is a
        /// column-major `projectionMatrix` per eye, and `view_matrices` is the
        /// column-major `view.transform.inverse.matrix` per eye (local-floor
        /// world -> eye). The wrapper maps that into production scene space,
        /// applies the GLES Y-flip correction, derives the scene-space camera
        /// basis for the production lighting/billboard uniforms, and calls
        /// `Renderer::render_external` with grass disabled.
        pub fn render(
            &mut self,
            framebuffer: web_sys::WebGlFramebuffer,
            width: u32,
            height: u32,
            viewports: &[f32],
            projections: &[f32],
            view_matrices: &[f32],
        ) -> Result<String, JsValue> {
            if width == 0 || height == 0 {
                return Err(JsValue::from_str("external target has zero size"));
            }
            let view_count = viewports.len() / 4;
            if view_count == 0 {
                return Err(JsValue::from_str("no eye viewports supplied"));
            }
            let view_count = view_count.min(MAX_EXTERNAL_VIEWS);
            if projections.len() < view_count * 16 || view_matrices.len() < view_count * 16 {
                return Err(JsValue::from_str("eye matrices are too short"));
            }

            let mut views = Vec::with_capacity(view_count);
            for index in 0..view_count {
                let viewport = [
                    viewports[index * 4],
                    viewports[index * 4 + 1],
                    viewports[index * 4 + 2],
                    viewports[index * 4 + 3],
                ];
                let view = mat4_from_slice(&view_matrices[index * 16..index * 16 + 16]);
                let projection = mat4_from_slice(&projections[index * 16..index * 16 + 16]);
                // XR supplies local-floor world -> eye. Map into production
                // scene space so the car at its spawn is directly ahead.
                let scene_view = view * self.scene_transform;
                let camera_world = scene_view.inverse();
                let eye = camera_world.col(3).truncate();
                let right = camera_world.col(0).truncate();
                let up = camera_world.col(1).truncate();
                // wgpu's GLES backend applies naga's ADJUST_COORDINATE_SPACE Y
                // flip to every target; a WebGL framebuffer already uses GL's
                // bottom-left origin, so cancel it (same as T3a/T3b).
                let flip_y = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
                let view_proj = flip_y * projection * scene_view;
                views.push(ExternalView {
                    viewport,
                    view_proj: view_proj.to_cols_array_2d(),
                    eye: eye.to_array(),
                    right: right.to_array(),
                    up: up.to_array(),
                });
            }

            ExternalTarget::ensure(
                &mut self.target,
                self.renderer.device(),
                &framebuffer,
                width,
                height,
            )?;
            let target = self
                .target
                .as_ref()
                .ok_or_else(|| JsValue::from_str("external target is missing"))?;
            self.renderer
                .render_external(target.view(), width, height, &views, false)?;
            self.frames += 1;
            Ok(self.renderer.external_state())
        }

        /// Update the nominal target size and drop the cached HAL wrapper.
        /// `render` also accepts a size each frame and recreates on change.
        pub fn resize(&mut self, width: u32, height: u32) {
            self.target = None;
            self.renderer
                .resize(width.max(1) as f32, height.max(1) as f32);
        }

        /// One-line renderer state: format, depth, MSAA, grass, draw counts.
        pub fn state(&self) -> String {
            self.renderer.external_state()
        }

        /// Whether the grass shader is enabled (always `false` for this spike).
        pub fn grass(&self) -> bool {
            self.renderer.grass_shader_enabled()
        }

        /// Whether grass-texture substitution is enabled.
        pub fn grass_texture(&self) -> bool {
            self.renderer.grass_texture_enabled()
        }

        pub fn external_mode(&self) -> bool {
            self.renderer.external_mode()
        }

        /// Current presentation camera: `chase`, `side`, `cockpit`, or
        /// `bonnet`.
        pub fn camera_mode(&self) -> String {
            self.view_mode.as_str().to_string()
        }

        /// Whether the outline/toon pass is enabled. Always `false` for the
        /// external/VR presentation unless explicitly re-enabled.
        pub fn toon(&self) -> bool {
            self.renderer.outline_enabled()
        }

        /// Select a presentation camera and update the renderer camera so the
        /// next flat self-test and XR frame use it.
        pub fn set_camera_mode(&mut self, mode: &str) {
            let Some(view_mode) = ViewMode::parse(mode) else {
                return;
            };
            let (scene_transform, flat_camera) = mode_framing(view_mode, self.car_world);
            let scene_camera = scene_camera_for(&scene_transform, &flat_camera);
            self.view_mode = view_mode;
            self.scene_transform = scene_transform;
            self.flat_camera = flat_camera;
            self.renderer
                .set_grass_center_xz(scene_camera.eye[0], scene_camera.eye[2]);
            self.renderer.set_camera(scene_camera);
        }

        pub fn frames(&self) -> u32 {
            self.frames
        }

        /// Compact production scene debug JSON (asset stats, spawns, meshes).
        pub fn scene_info(&self) -> String {
            self.debug_info.clone()
        }

        /// Camera used by the flat/offscreen self-test, expressed in the same
        /// XR local-floor space as the headset pose. It tracks `camera_mode()`
        /// so each preset can be verified headlessly.
        pub fn flat_camera(&self) -> String {
            serde_json::json!({
                "eye": self.flat_camera.eye,
                "target": self.flat_camera.target,
                "fovY": self.flat_camera.fov_y,
            })
            .to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingSink {
        visible: std::collections::HashMap<usize, bool>,
        model: std::collections::HashMap<usize, Mat4>,
        alpha: std::collections::HashMap<usize, f32>,
    }

    impl MeshSink for RecordingSink {
        fn set_mesh_visible(&mut self, index: usize, visible: bool) {
            self.visible.insert(index, visible);
        }
        fn set_mesh_model(&mut self, index: usize, model: Mat4) {
            self.model.insert(index, model);
        }
        fn set_mesh_emissive(&mut self, _index: usize, _emissive: [f32; 3]) {}
        fn set_mesh_alpha(&mut self, index: usize, alpha: f32) {
            self.alpha.insert(index, alpha);
        }
        fn set_shadow_decal(
            &mut self,
            _index: usize,
            _base: [f32; 3],
            _normal: [f32; 3],
            _yaw: f32,
            _width: f32,
            _length: f32,
            _light: [f32; 3],
            _height: f32,
        ) {
        }
        fn sun_direction(&self) -> [f32; 3] {
            [0.0; 3]
        }
    }

    fn sample_ghost_rig() -> CarRig {
        CarRig {
            body_mesh_index: 0,
            body_local: Mat4::IDENTITY,
            extra_body_meshes: vec![1],
            cabin_meshes: Vec::new(),
            glass_mesh_index: Some(2),
            brake_light_mesh_index: Some(3),
            reverse_light_mesh_index: Some(4),
            dashboard_mesh_index: None,
            dashboard_local: Mat4::IDENTITY,
            speedometer_face_mesh_index: None,
            rpm_face_mesh_index: None,
            cockpit_needles: Vec::new(),
            cockpit_covers: Vec::new(),
            gear_segments: Vec::new(),
            wheels: vec![crate::scene::RigWheel {
                mesh_index: 5,
                local_model: Mat4::IDENTITY,
                is_front: true,
                radius: 0.3,
                width: 0.2,
            }],
            steering_mesh_index: None,
            steering_local: Mat4::IDENTITY,
            steering_placement: SteeringWheelPlacement::IDENTITY,
            decal_mesh_index: Some(6),
            decal_width: 0.5,
            decal_length: 1.0,
        }
    }

    #[test]
    fn remote_ghost_toggles_rig_alpha() {
        let rig = sample_ghost_rig();
        let mut sink = RecordingSink::default();

        set_rig_ghost(&mut sink, &rig, true);
        assert_eq!(sink.alpha.len(), 7);
        for index in 0..=6 {
            let alpha = sink.alpha[&index];
            assert!(
                (alpha - REMOTE_GHOST_ALPHA).abs() < f32::EPSILON,
                "mesh {index} alpha {alpha}"
            );
        }

        set_rig_ghost(&mut sink, &rig, false);
        for index in 0..=6 {
            assert_eq!(sink.alpha[&index], 1.0, "mesh {index}");
        }
    }

    fn assert_vec3_close(actual: &serde_json::Value, expected: [f32; 3]) {
        let actual = actual.as_array().expect("coordinate array");
        assert_eq!(actual.len(), 3);
        for (index, expected) in expected.into_iter().enumerate() {
            let actual = actual[index].as_f64().expect("coordinate") as f32;
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
    }

    #[test]
    fn steering_wheel_spins_about_local_z_in_rig_updates() {
        let mut rig = sample_ghost_rig();
        rig.steering_mesh_index = Some(7);
        rig.steering_placement = SteeringWheelPlacement {
            position: [0.1, 0.2, 0.3],
            rotation_deg: [10.0, 20.0, 30.0],
            scale: 1.1,
        };
        rig.steering_local = rig.steering_placement.matrix();

        assert_eq!(STEERING_WHEEL_RATIO, 12.0);
        let steer = 0.1_f32;
        let (index, model) = steering_wheel_model(Mat4::IDENTITY, &rig, steer)
            .expect("rig with steering wheel has a model");
        assert_eq!(index, 7);
        let expected = rig.steering_local * Mat4::from_rotation_z(steer * STEERING_WHEEL_RATIO);
        assert_eq!(model, expected);

        // A point on the wheel plane (local XY) rotates in-plane; the column
        // axis (model local +Z) is unchanged by the steering spin.
        let identity_rig = CarRig {
            steering_local: Mat4::IDENTITY,
            steering_mesh_index: Some(7),
            ..rig.clone()
        };
        let (_, spin_only) =
            steering_wheel_model(Mat4::IDENTITY, &identity_rig, steer).expect("spin model");
        let angle = steer * STEERING_WHEEL_RATIO;
        assert!(
            angle > 0.0,
            "positive left steer must spin positive about +Z"
        );
        let rotated = spin_only.transform_point3(Vec3::new(1.0, 0.0, 0.0));
        let expected_point = Vec3::new(angle.cos(), angle.sin(), 0.0);
        assert!((rotated - expected_point).length() < 1e-5, "{rotated:?}");
        let top = spin_only.transform_point3(Vec3::new(0.0, 1.0, 0.0));
        assert!(
            top.x < 0.0,
            "top of wheel moves left on a left turn: {top:?}"
        );
        assert!((spin_only.transform_vector3(Vec3::Z) - Vec3::Z).length() < 1e-5);

        // The style/legacy update loop uses the same local-Z spin helper.
        let mut sink = RecordingSink::default();
        let mut state = VehicleState {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            wheels: [WheelState::default(); 4],
            engine_rpm: 0.0,
            gear: 1,
            steering_rack_torque: 0.0,
            tick: 0,
        };
        state.wheels[0].steer_angle = steer;
        update_style_car_rig(
            &mut sink,
            &rig,
            Vec3::ZERO,
            Quat::IDENTITY,
            &state,
            0.0,
            true,
        );
        let written = sink.model.get(&7).copied().expect("steering model written");
        assert_eq!(written, expected);
    }

    #[test]
    fn body_cabin_models_follow_the_car_in_local_remote_and_style_updates() {
        let mut rig = sample_ghost_rig();
        rig.body_local = Mat4::from_translation(Vec3::new(0.1, 0.2, 0.3));
        rig.cabin_meshes = vec![8];
        let position = Vec3::new(4.0, 0.5, -3.0);
        let rotation = Quat::from_rotation_y(0.4);
        let car_world = Mat4::from_rotation_translation(rotation, position);
        let expected = car_world * rig.body_local;
        let state = VehicleState {
            position,
            rotation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            wheels: [WheelState::default(); 4],
            engine_rpm: 0.0,
            gear: 1,
            steering_rack_torque: 0.0,
            tick: 0,
        };

        // Local update_visuals path shares this body-model helper.
        let mut local = RecordingSink::default();
        set_rig_body_model(&mut local, &rig, car_world);
        assert_eq!(local.model.get(&8).copied(), Some(expected));
        assert_eq!(local.model.get(&8), local.model.get(&0));

        let mut remote = RecordingSink::default();
        update_remote_rig(&mut remote, &rig, &state, 0.0, false);
        assert_eq!(remote.model.get(&8).copied(), Some(expected));
        assert_eq!(remote.model.get(&8), remote.model.get(&0));

        let mut style = RecordingSink::default();
        update_style_car_rig(&mut style, &rig, position, rotation, &state, 0.0, true);
        assert_eq!(style.model.get(&8).copied(), Some(expected));
        assert_eq!(style.model.get(&8), style.model.get(&0));
    }

    #[test]
    fn rig_models_use_physics_pose_directly_without_compression_lift() {
        let mut rig = sample_ghost_rig();
        rig.body_local = Mat4::from_translation(Vec3::new(0.1, 0.2, 0.3));
        rig.cabin_meshes = vec![8];
        rig.wheels[0].local_model =
            Mat4::from_rotation_y(0.2) * Mat4::from_translation(Vec3::new(0.8, 0.3, 1.2));
        let position = Vec3::new(4.0, 0.5, -3.0);
        let rotation = Quat::from_rotation_y(0.4);
        let physics_world = Mat4::from_rotation_translation(rotation, position);
        let mut state = test_vehicle_state(position, rotation);
        // Non-zero compression represents static physics preload; the visual
        // rig must not lift or shift the wheels relative to the body.
        state.wheels[0].suspension_compression = 0.12;
        state.wheels[1].suspension_compression = 0.28;
        state.wheels[2].suspension_compression = 0.04;
        state.wheels[3].suspension_compression = 0.08;
        state.wheels[0].steer_angle = 0.3;
        state.wheels[0].spin_angle = 0.7;

        let check = |sink: &RecordingSink, state: &VehicleState, label: &str| {
            let wheel_state = state.wheels[0];
            let wheel_rotation = Mat4::from_rotation_y(wheel_state.steer_angle)
                * Mat4::from_rotation_x(-wheel_state.spin_angle);
            let body_expected = physics_world * rig.body_local;
            let wheel_expected = physics_world * rig.wheels[0].local_model * wheel_rotation;
            for index in [0usize, 1, 8] {
                assert_eq!(
                    sink.model.get(&index).copied(),
                    Some(body_expected),
                    "{label}: body mesh {index} must use the physics pose directly"
                );
            }
            assert_eq!(
                sink.model.get(&5).copied(),
                Some(wheel_expected),
                "{label}: wheel must use the physics pose directly"
            );

            let relative_actual = sink.model[&0].inverse() * sink.model[&5];
            let relative_expected =
                rig.body_local.inverse() * rig.wheels[0].local_model * wheel_rotation;
            let relative_diff = relative_actual - relative_expected;
            assert!(
                relative_diff
                    .to_cols_array()
                    .iter()
                    .all(|value| value.abs() < 1e-5),
                "{label}: wheel-to-body authored transform must stay unchanged"
            );
        };

        let mut local = RecordingSink::default();
        set_rig_body_model(&mut local, &rig, physics_world);
        set_rig_wheel_models(&mut local, &rig, physics_world, &state);
        check(&local, &state, "local");

        let mut remote = RecordingSink::default();
        update_remote_rig(&mut remote, &rig, &state, 0.0, false);
        check(&remote, &state, "remote");

        let mut style = RecordingSink::default();
        update_style_car_rig(&mut style, &rig, position, rotation, &state, 0.0, true);
        check(&style, &state, "style");
    }

    #[test]
    fn body_lights_extra_mesh_is_visible_and_follows_the_car_in_exterior_updates() {
        let mut rig = sample_ghost_rig();
        rig.extra_body_meshes = vec![1, 8];
        rig.body_local = Mat4::from_translation(Vec3::new(0.1, 0.2, 0.3));
        let mut sink = RecordingSink::default();
        set_rig_exterior_visible(&mut sink, &rig, true);
        assert_eq!(sink.visible.get(&8), Some(&true));
        set_rig_exterior_visible(&mut sink, &rig, false);
        assert_eq!(sink.visible.get(&8), Some(&false));

        let position = Vec3::new(4.0, 0.5, -3.0);
        let rotation = Quat::from_rotation_y(0.4);
        let car_world = Mat4::from_rotation_translation(rotation, position);
        let expected = car_world * rig.body_local;
        let state = VehicleState {
            position,
            rotation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            wheels: [WheelState::default(); 4],
            engine_rpm: 0.0,
            gear: 1,
            steering_rack_torque: 0.0,
            tick: 0,
        };

        let mut local = RecordingSink::default();
        set_rig_body_model(&mut local, &rig, car_world);
        assert_eq!(local.model.get(&8).copied(), Some(expected));

        let mut remote = RecordingSink::default();
        update_remote_rig(&mut remote, &rig, &state, 0.0, false);
        assert_eq!(remote.model.get(&8).copied(), Some(expected));

        let mut style = RecordingSink::default();
        update_style_car_rig(&mut style, &rig, position, rotation, &state, 0.0, true);
        assert_eq!(style.model.get(&8).copied(), Some(expected));
    }

    #[test]
    fn body_cabin_shows_only_in_local_cockpit_and_hides_for_exterior_and_remotes() {
        let mut rig = sample_ghost_rig();
        rig.cabin_meshes = vec![8];

        for mode in [
            CameraMode::Chase,
            CameraMode::Bonnet,
            CameraMode::Isometric,
            CameraMode::Orbit,
        ] {
            let mut sink = RecordingSink::default();
            set_rig_cockpit_visible(&mut sink, &rig, cockpit_interior_visible(mode));
            assert_eq!(
                sink.visible.get(&8),
                Some(&false),
                "local cabin must hide in {mode:?}"
            );
        }

        let mut local_cockpit = RecordingSink::default();
        set_rig_cockpit_visible(
            &mut local_cockpit,
            &rig,
            cockpit_interior_visible(CameraMode::Cockpit),
        );
        assert_eq!(local_cockpit.visible.get(&8), Some(&true));

        // Remote/exterior rigs always keep the cabin hidden, whether shown or
        // hidden as an exterior car.
        for visible in [true, false] {
            let mut remote = RecordingSink::default();
            set_rig_exterior_visible(&mut remote, &rig, visible);
            assert_eq!(remote.visible.get(&8), Some(&false));
        }
    }

    #[test]
    fn steering_wheel_visibility_matches_cockpit_interior_only() {
        assert!(cockpit_interior_visible(CameraMode::Cockpit));
        for mode in [
            CameraMode::Chase,
            CameraMode::Bonnet,
            CameraMode::Isometric,
            CameraMode::Orbit,
        ] {
            assert!(
                !cockpit_interior_visible(mode),
                "{mode:?} must hide interior"
            );
        }

        let mut rig = sample_ghost_rig();
        rig.steering_mesh_index = Some(9);
        let mut sink = RecordingSink::default();
        set_rig_cockpit_visible(&mut sink, &rig, true);
        assert_eq!(sink.visible.get(&9), Some(&true));
        set_rig_cockpit_visible(&mut sink, &rig, false);
        assert_eq!(sink.visible.get(&9), Some(&false));
        set_rig_exterior_visible(&mut sink, &rig, false);
        assert_eq!(sink.visible.get(&9), Some(&false));

        // Exterior visibility toggles must not force the interior wheel back on.
        sink.visible.clear();
        set_rig_exterior_visible(&mut sink, &rig, true);
        assert!(!sink.visible.contains_key(&9));
    }

    #[test]
    fn steering_wheel_live_setter_getter_shape_and_validation() {
        let placement = validate_steering_wheel(&[-0.35, 0.82, -0.18], &[10.0, 90.0, 20.0], 0.8)
            .expect("valid placement");
        assert_eq!(placement.position, [-0.35, 0.82, -0.18]);
        assert_eq!(placement.rotation_deg, [10.0, 90.0, 20.0]);
        assert_eq!(placement.scale, 0.8);

        let mut rig = sample_ghost_rig();
        rig.steering_mesh_index = Some(7);
        set_rig_steering_wheel(&mut rig, placement);
        assert_eq!(rig.steering_placement, placement);
        assert_eq!(rig.steering_local, placement.matrix());
        let json = steering_wheel_json(rig.steering_placement);
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse getter json");
        assert_vec3_close(&value["position"], [-0.35, 0.82, -0.18]);
        assert_vec3_close(&value["rotationDeg"], [10.0, 90.0, 20.0]);
        assert!((value["scale"].as_f64().expect("scale") - 0.8).abs() < 1e-6);
        assert!(value.get("rotation_deg").is_none());

        for (position, rotation, scale) in [
            (&[0.0, 0.0][..], &[0.0, 0.0, 0.0][..], 1.0),
            (&[0.0, 0.0, 0.0][..], &[0.0, 0.0][..], 1.0),
            (&[0.0, 0.0, 0.0][..], &[0.0, 0.0, 0.0][..], 0.0),
            (&[0.0, 0.0, 0.0][..], &[0.0, 0.0, 0.0][..], -1.0),
            (&[f32::NAN, 0.0, 0.0][..], &[0.0, 0.0, 0.0][..], 1.0),
            (&[0.0, 0.0, 0.0][..], &[0.0, f32::INFINITY, 0.0][..], 1.0),
            (&[0.0, 0.0, 0.0][..], &[0.0, 0.0, 0.0][..], f32::NAN),
            (&[0.0, 0.0, 0.0, 0.0][..], &[0.0, 0.0, 0.0][..], 1.0),
        ] {
            assert!(
                validate_steering_wheel(position, rotation, scale).is_err(),
                "invalid placement must be rejected: {position:?} {rotation:?} {scale}"
            );
        }
    }

    #[test]
    fn cockpit_camera_json_shape() {
        let shot = CameraShot {
            eye: [0.1, 1.2, 0.3],
            target: [0.1, 1.1, -20.0],
            fov_y: 1.0,
        };
        let value: serde_json::Value =
            serde_json::from_str(&cockpit_camera_json(&shot)).expect("parse cockpit camera");
        assert_vec3_close(&value["eye"], [0.1, 1.2, 0.3]);
        assert_vec3_close(&value["target"], [0.1, 1.1, -20.0]);
        assert!((value["fovY"].as_f64().expect("fov") - 1.0).abs() < 1e-6);
    }

    fn test_bounds() -> sim_types::Aabb {
        sim_types::Aabb {
            min: [-1.0, 0.0, -2.0],
            max: [1.0, 1.0, 2.0],
        }
    }

    fn test_calibration() -> CarCalibration {
        CarCalibration {
            cockpit_camera: Some(sim_types::CameraShotCalibration {
                eye: [0.12, 1.13, 0.07],
                target: [0.12, 1.03, -18.0],
                fov_y: 1.1,
            }),
            bonnet_camera: Some(sim_types::CameraShotCalibration {
                eye: [0.0, 1.31, 0.05],
                target: [0.0, 1.11, -19.0],
                fov_y: 0.95,
            }),
            dash: Some(sim_types::DashCalibration {
                speed: [0.1, -0.02, 0.03],
                rpm: [-0.04, 0.05, 0.0],
                gear: [0.0, 0.01, -0.02],
            }),
            collision_box: Some(sim_types::CollisionBoxCalibration {
                half_width: 0.86,
                half_length: 2.12,
                center_x: -0.04,
                center_z: 0.07,
            }),
            steering_wheel: Some(sim_types::SteeringWheelCalibration {
                position: [-0.35, 0.82, -0.18],
                rotation_deg: [0.0, 90.0, 0.0],
                scale: 1.0,
            }),
        }
    }

    #[test]
    fn calibration_overrides_heuristics_dials_and_collision_box() {
        let bounds = test_bounds();
        let calibration = test_calibration();
        let mut tuning = TuningConfig::default();
        let applied =
            apply_local_car_calibration(&mut tuning, &bounds, true, 700.0, Some(&calibration));

        assert_eq!(tuning.camera.cockpit.eye, [0.12, 1.13, 0.07]);
        assert_eq!(tuning.camera.cockpit.target, [0.12, 1.03, -18.0]);
        assert_eq!(tuning.camera.cockpit.fov_y, 1.1);
        assert_eq!(tuning.camera.bonnet.eye, [0.0, 1.31, 0.05]);
        assert_eq!(tuning.camera.bonnet.target, [0.0, 1.11, -19.0]);
        assert_eq!(tuning.camera.bonnet.fov_y, 0.95);
        assert_eq!(
            applied.cockpit_dial_offsets,
            [[0.1, -0.02, 0.03], [-0.04, 0.05, 0.0], [0.0, 0.01, -0.02],]
        );
        assert_eq!(
            applied.collision_box,
            CollisionBox {
                half_width: 0.86,
                half_length: 2.12,
                center_x: -0.04,
                center_z: 0.07,
            }
        );
        assert_ne!(applied.collision_box, CollisionBox::from_aabb(&bounds));
    }

    #[test]
    fn absent_calibration_preserves_heuristics_dials_and_box_fallback() {
        let bounds = test_bounds();
        let mut tuning = TuningConfig::default();
        let defaults = TuningConfig::default().camera;
        let applied = apply_local_car_calibration(&mut tuning, &bounds, false, 1_270.0, None);
        assert_eq!(tuning.camera.cockpit.eye, defaults.cockpit.eye);
        assert_eq!(tuning.camera.cockpit.target, defaults.cockpit.target);
        assert_eq!(tuning.camera.cockpit.fov_y, defaults.cockpit.fov_y);
        assert_eq!(tuning.camera.bonnet.eye, defaults.bonnet.eye);
        assert_eq!(tuning.camera.bonnet.target, defaults.bonnet.target);
        assert_eq!(tuning.camera.bonnet.fov_y, defaults.bonnet.fov_y);
        assert_eq!(applied.cockpit_dial_offsets, [[0.0; 3]; 3]);
        assert_eq!(applied.collision_box, CollisionBox::from_aabb(&bounds));

        let mut interior = TuningConfig::default();
        let applied = apply_local_car_calibration(&mut interior, &bounds, true, 1_270.0, None);
        assert_eq!(interior.camera.cockpit.eye, [-0.4, 1.10, 0.1]);
        assert_eq!(interior.camera.cockpit.target, [-0.4, 1.00, -20.3]);
        assert_eq!(interior.camera.cockpit.fov_y, 1.0);
        assert_eq!(applied.collision_box, CollisionBox::from_aabb(&bounds));

        let mut light = TuningConfig::default();
        apply_local_car_calibration(&mut light, &bounds, false, 700.0, None);
        assert_eq!(light.camera.cockpit.eye, [0.0, 0.84, 0.16]);
        assert_eq!(light.camera.cockpit.target, [0.0, 0.78, -20.0]);
        assert_eq!(light.camera.cockpit.fov_y, 1.0);
    }

    #[test]
    fn partial_calibration_leaves_absent_fields_on_fallbacks() {
        let bounds = test_bounds();
        let calibration = CarCalibration {
            cockpit_camera: None,
            bonnet_camera: None,
            dash: None,
            collision_box: Some(sim_types::CollisionBoxCalibration {
                half_width: 0.91,
                half_length: 2.05,
                center_x: 0.0,
                center_z: 0.02,
            }),
            steering_wheel: None,
        };
        let mut tuning = TuningConfig::default();
        let applied =
            apply_local_car_calibration(&mut tuning, &bounds, true, 1_270.0, Some(&calibration));
        let default_bonnet = TuningConfig::default().camera.bonnet;
        assert_eq!(tuning.camera.cockpit.eye, [-0.4, 1.10, 0.1]);
        assert_eq!(tuning.camera.bonnet.eye, default_bonnet.eye);
        assert_eq!(tuning.camera.bonnet.target, default_bonnet.target);
        assert_eq!(tuning.camera.bonnet.fov_y, default_bonnet.fov_y);
        assert_eq!(applied.cockpit_dial_offsets, [[0.0; 3]; 3]);
        assert_eq!(
            applied.collision_box,
            CollisionBox {
                half_width: 0.91,
                half_length: 2.05,
                center_x: 0.0,
                center_z: 0.02,
            }
        );
    }

    #[test]
    fn camera_shot_validation_updates_and_clamps_values() {
        let shot = validate_camera_shot(&[0.1, 1.2, 0.3], &[0.1, 1.1, -20.0], 5.0, "cockpit")
            .expect("valid cockpit shot");
        assert_eq!(shot.eye, [0.1, 1.2, 0.3]);
        assert_eq!(shot.target, [0.1, 1.1, -20.0]);
        assert_eq!(shot.fov_y, 3.0);

        let clamped_low = validate_camera_shot(&[0.0; 3], &[0.0, 0.0, -1.0], 0.01, "bonnet")
            .expect("valid bonnet shot");
        assert_eq!(clamped_low.fov_y, 0.1);

        assert_eq!(
            validate_camera_shot(&[0.0; 2], &[0.0; 3], 1.0, "bonnet")
                .expect_err("short eye must fail"),
            "bonnet eye/target need three values"
        );
        assert_eq!(
            validate_camera_shot(&[f32::NAN, 0.0, 0.0], &[0.0; 3], 1.0, "cockpit")
                .expect_err("non-finite eye must fail"),
            "cockpit camera values must be finite"
        );
        assert_eq!(
            validate_camera_shot(&[0.0; 3], &[0.0; 3], f32::INFINITY, "cockpit")
                .expect_err("non-finite fov must fail"),
            "cockpit camera values must be finite"
        );
    }

    #[test]
    fn collision_box_validation_and_json_shape() {
        let box_ = validate_collision_box(0.86, 2.12, -0.04, 0.07).expect("valid box");
        assert_eq!(
            box_,
            CollisionBox {
                half_width: 0.86,
                half_length: 2.12,
                center_x: -0.04,
                center_z: 0.07,
            }
        );
        assert_eq!(
            validate_collision_box(f32::NAN, 2.0, 0.0, 0.0),
            Err("collision box values must be finite")
        );
        assert_eq!(
            validate_collision_box(0.0, 2.0, 0.0, 0.0),
            Err("collision box half extents must be positive")
        );
        assert_eq!(
            validate_collision_box(1.0, -2.0, 0.0, 0.0),
            Err("collision box half extents must be positive")
        );

        let value: serde_json::Value =
            serde_json::from_str(&collision_box_json(&box_)).expect("parse collision box");
        let number = |key: &str| value[key].as_f64().expect("numeric field");
        assert!((number("halfWidth") - 0.86).abs() < 1e-5);
        assert!((number("halfLength") - 2.12).abs() < 1e-5);
        assert!((number("centerX") + 0.04).abs() < 1e-5);
        assert!((number("centerZ") - 0.07).abs() < 1e-5);
        assert!(value.get("half_width").is_none());
    }

    #[test]
    fn drive_viewer_exposes_render_current_with_flat_signature() {
        let render_current: fn(&mut DriveViewer) -> Result<(), JsValue> =
            DriveViewer::render_current;
        let _ = render_current;
    }

    #[test]
    fn set_camera_mode_accepts_orbit_and_reports_it() {
        let orbit = CameraMode::parse("orbit");
        assert_eq!(orbit, CameraMode::Orbit);
        assert_eq!(orbit.as_str(), "orbit");
        assert_eq!(CameraMode::parse("ORBIT"), CameraMode::Orbit);
        assert_eq!(CameraMode::parse("Orbit"), CameraMode::Orbit);

        assert_eq!(CameraMode::parse("chase"), CameraMode::Chase);
        assert_eq!(CameraMode::parse("bonnet"), CameraMode::Bonnet);
        assert_eq!(CameraMode::parse("cockpit"), CameraMode::Cockpit);
        assert_eq!(CameraMode::parse("isometric"), CameraMode::Isometric);
        assert_eq!(CameraMode::parse("top"), CameraMode::Isometric);
        assert_eq!(CameraMode::parse("unknown"), CameraMode::Chase);
        assert_eq!(CameraMode::Chase.as_str(), "chase");
        assert_eq!(CameraMode::Bonnet.as_str(), "bonnet");
        assert_eq!(CameraMode::Cockpit.as_str(), "cockpit");
        assert_eq!(CameraMode::Isometric.as_str(), "isometric");
    }

    #[test]
    fn drive_camera_depth_near_is_selected_per_mode() {
        assert_eq!(camera_depth_near(CameraMode::Isometric), 2.0);
        assert_eq!(camera_depth_near(CameraMode::Chase), 0.25);
        assert_eq!(camera_depth_near(CameraMode::Orbit), 0.25);
        assert_eq!(camera_depth_near(CameraMode::Bonnet), 0.1);
        assert_eq!(camera_depth_near(CameraMode::Cockpit), 0.1);
        assert_eq!(DRIVE_DEPTH_FAR, 5000.0);
    }

    #[test]
    fn orbit_camera_validation_updates_and_clamps_values() {
        let orbit = validate_orbit_camera(0.5, 0.2, 4.0, 1.0).expect("valid orbit camera");
        assert_eq!(
            orbit,
            OrbitCamera {
                yaw: 0.5,
                pitch: 0.2,
                distance: 4.0,
                target_height: 1.0,
            }
        );

        let low = validate_orbit_camera(-7.0, -2.0, 0.1, -3.0).expect("clamped low orbit");
        assert_eq!(low.yaw, -7.0);
        assert_eq!(low.pitch, ORBIT_PITCH_MIN);
        assert_eq!(low.distance, ORBIT_DISTANCE_MIN);
        assert_eq!(low.target_height, ORBIT_TARGET_HEIGHT_MIN);

        let high = validate_orbit_camera(2.4, 9.0, 100.0, 10.0).expect("clamped high orbit");
        assert_eq!(high.yaw, 2.4);
        assert_eq!(high.pitch, ORBIT_PITCH_MAX);
        assert_eq!(high.distance, ORBIT_DISTANCE_MAX);
        assert_eq!(high.target_height, ORBIT_TARGET_HEIGHT_MAX);

        for (yaw, pitch, distance, target_height) in [
            (f32::NAN, 0.0, 1.0, 0.0),
            (0.0, f32::INFINITY, 1.0, 0.0),
            (0.0, 0.0, f32::NAN, 0.0),
            (0.0, 0.0, 1.0, f32::NEG_INFINITY),
        ] {
            assert_eq!(
                validate_orbit_camera(yaw, pitch, distance, target_height),
                Err("orbit camera values must be finite")
            );
        }
    }

    #[test]
    fn orbit_camera_json_shape() {
        let orbit = OrbitCamera::default();
        let value: serde_json::Value =
            serde_json::from_str(&orbit_camera_json(&orbit)).expect("parse orbit camera");
        assert_eq!(value.as_object().map(|object| object.len()), Some(4));
        let number = |key: &str| value[key].as_f64().expect("numeric field");
        assert!((number("yaw") - 2.4).abs() < 1e-6);
        assert!((number("pitch") - 0.35).abs() < 1e-6);
        assert!((number("distance") - 6.5).abs() < 1e-6);
        assert!((number("targetHeight") - 0.7).abs() < 1e-6);
        assert!(value.get("target_height").is_none());
    }

    #[test]
    fn orbit_camera_pose_matches_expected_eye_and_target() {
        let position = Vec3::new(3.0, 1.5, -4.0);
        let level = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 6.5,
            target_height: 0.7,
        };
        let camera = orbit_camera_pose(position, &level);
        let eye = Vec3::from_array(camera.eye);
        let target = Vec3::from_array(camera.target);
        assert!(
            (eye - Vec3::new(3.0, 2.2, 2.5)).length() < 1e-5,
            "eye {eye:?}"
        );
        assert!(
            (target - Vec3::new(3.0, 2.2, -4.0)).length() < 1e-5,
            "target {target:?}"
        );
        assert_eq!(camera.fov_y, 1.0);

        let orbit = OrbitCamera {
            yaw: FRAC_PI_2,
            pitch: 0.5,
            distance: 8.0,
            target_height: 0.7,
        };
        let position = Vec3::new(2.0, 0.5, -3.0);
        let camera = orbit_camera_pose(position, &orbit);
        let focus = position + Vec3::Y * 0.7;
        let expected_eye = focus + Vec3::new(0.5f32.cos() * 8.0, 0.5f32.sin() * 8.0, 0.0);
        assert!((Vec3::from_array(camera.eye) - expected_eye).length() < 1e-5);
        assert!((Vec3::from_array(camera.target) - focus).length() < 1e-5);
        assert_eq!(camera.fov_y, 1.0);

        // Published camera JSON stays valid for the orbit pose.
        let value: serde_json::Value =
            serde_json::from_str(&camera_json(&camera)).expect("parse camera json");
        assert_vec3_close(&value["eye"], camera.eye);
        assert_vec3_close(&value["target"], camera.target);
        assert!((value["fovY"].as_f64().expect("fov") - 1.0).abs() < 1e-6);
    }

    #[test]
    fn car_calibration_json_is_snake_case_or_null() {
        assert_eq!(car_calibration_json(&None), "null");

        let calibration = test_calibration();
        let json = car_calibration_json(&Some(calibration.clone()));
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse calibration");
        let object = value.as_object().expect("calibration object");
        for key in [
            "cockpit_camera",
            "bonnet_camera",
            "dash",
            "collision_box",
            "steering_wheel",
        ] {
            assert!(object.contains_key(key), "missing {key}");
        }
        assert!(value["cockpit_camera"].get("fov_y").is_some());
        assert!(value["collision_box"].get("half_width").is_some());
        assert!(value.get("cockpitCamera").is_none());
        let decoded: CarCalibration = serde_json::from_str(&json).expect("decode calibration json");
        assert_eq!(decoded, calibration);
    }

    #[test]
    fn xr_reference_shape_and_world_transform() {
        let shot = CameraShot {
            eye: [0.0, 1.0, 0.0],
            target: [0.0, 1.0, -1.0],
            fov_y: 0.9,
        };
        let rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let value: serde_json::Value = serde_json::from_str(&xr_reference_json(
            [2.0, 0.0, 3.0],
            rotation.to_array(),
            &shot,
            "cockpit",
        ))
        .expect("parse xr reference");

        assert_eq!(value["cameraMode"], serde_json::json!("cockpit"));
        assert_vec3_close(&value["car"]["position"], [2.0, 0.0, 3.0]);
        assert_vec3_close(&value["cockpit"]["eye"], [0.0, 1.0, 0.0]);
        assert_vec3_close(&value["world"]["eye"], [2.0, 1.0, 3.0]);
        assert_vec3_close(&value["world"]["target"], [1.0, 1.0, 3.0]);
        assert_vec3_close(&value["world"]["up"], [0.0, 1.0, 0.0]);
    }
    use sim_types::{
        Aabb, AeroSpec, BrakeSpec, DriveLayout, DrivetrainSpec, EngineSpec, Layout,
        LayoutDirection, PacejkaCoefficients, SectorSpec, SpawnPoint, StartFinish, SteeringSpec,
        SurfaceSpec, SuspensionSpec, TireSpec, TorquePoint, TrackCollision, TrackMetadata,
        WheelPhysics, RACE_DATA_VERSION,
    };
    use std::f32::consts::FRAC_PI_2;

    fn sample_race() -> RaceData {
        RaceData {
            version: RACE_DATA_VERSION,
            layout: Layout {
                layout_id: String::from("main"),
                closed: true,
                direction: LayoutDirection::Forward,
                points: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
                half_width: 5.0,
            },
            start_finish: StartFinish {
                section_id: String::from("start"),
                fraction: 0.0,
                position: [0.0, 0.0, 0.0],
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            },
            sectors: vec![SectorSpec {
                name: String::from("sector_1"),
                start_fraction: 0.0,
                end_fraction: 1.0,
            }],
        }
    }

    #[test]
    fn race_view_unavailable_serializes_contract_shape() {
        let json = race_view_json(None);
        assert_eq!(json, "{\"available\":false}");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse race view");
        assert_eq!(value.as_object().map(|object| object.len()), Some(1));
        assert_eq!(value["available"], serde_json::Value::Bool(false));
    }

    #[test]
    fn race_view_available_serializes_contract_shape() {
        let race = sample_race();
        let json = race_view_json(Some(&race));
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse race view");
        assert_eq!(value["available"], serde_json::Value::Bool(true));
        assert_eq!(value["version"], serde_json::json!(RACE_DATA_VERSION));
        assert_eq!(value["layout"]["layout_id"], serde_json::json!("main"));
        assert_eq!(value["layout"]["closed"], serde_json::Value::Bool(true));
        assert_eq!(value["layout"]["direction"], serde_json::json!("forward"));
        assert_eq!(value["layout"]["points"].as_array().map(Vec::len), Some(2));
        assert_eq!(
            value["start_finish"]["section_id"],
            serde_json::json!("start")
        );
        assert_eq!(value["sectors"][0]["name"], serde_json::json!("sector_1"));

        let mut keys = value
            .as_object()
            .expect("race view object")
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["available", "layout", "sectors", "start_finish", "version"]
        );
    }

    #[test]
    fn race_state_unavailable_serializes_contract_shape() {
        let json = race_state_json(None);
        assert_eq!(json, "{\"available\":false}");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse race state");
        assert_eq!(value.as_object().map(|object| object.len()), Some(1));
        assert_eq!(value["available"], serde_json::Value::Bool(false));
    }

    #[test]
    fn race_state_available_serializes_all_contract_fields() {
        let tracker = RaceTracker::new(&sample_race());
        let json = race_state_json(Some(&tracker));
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse race state");

        assert_eq!(value["available"], serde_json::Value::Bool(true));
        assert_eq!(value["lap"], serde_json::json!(1));
        assert_eq!(value["sector"], serde_json::json!(1));
        assert_eq!(value["progress"], serde_json::json!(0.0));
        assert_eq!(value["distance_m"], serde_json::json!(0.0));
        assert_eq!(value["wrong_way"], serde_json::Value::Bool(false));
        assert_eq!(value["started"], serde_json::Value::Bool(false));
        assert_eq!(value["current_lap_time"], serde_json::json!(0.0));

        let mut keys = value
            .as_object()
            .expect("race state object")
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "available",
                "best_lap_time",
                "current_lap_time",
                "distance_m",
                "lap",
                "last_lap_time",
                "progress",
                "sector",
                "started",
                "wrong_way"
            ]
        );
    }

    #[test]
    fn race_state_available_without_lap_times_is_null() {
        let tracker = RaceTracker::new(&sample_race());
        let value = race_state_value(Some(&tracker));

        assert!(value["last_lap_time"].is_null());
        assert!(value["best_lap_time"].is_null());
    }

    #[test]
    fn contact_effect_sample_rejects_non_finite_off_and_negligible() {
        assert!(contact_effect_sample(f32::NAN, 0.0, 0.0, 5.0, ParticleQuality::High).is_none());
        assert!(
            contact_effect_sample(0.0, f32::INFINITY, 0.0, 5.0, ParticleQuality::High).is_none()
        );
        assert!(contact_effect_sample(0.0, 0.0, f32::NAN, 5.0, ParticleQuality::High).is_none());
        assert!(contact_effect_sample(0.0, 0.0, 0.0, f32::NAN, ParticleQuality::High).is_none());
        assert!(contact_effect_sample(0.0, 0.0, 0.0, 5.0, ParticleQuality::Off).is_none());
        assert!(contact_effect_sample(0.0, 0.0, 0.0, 0.0, ParticleQuality::High).is_none());
    }

    #[test]
    fn contact_effect_sample_clamps_coordinates() {
        let (point, _) = contact_effect_sample(1.0e9, -1.0e9, 300.0, 5.0, ParticleQuality::High)
            .expect("finite sample");
        assert_eq!(point.x, CONTACT_MAX_COORD);
        assert_eq!(point.y, -CONTACT_MAX_COORD);
        assert_eq!(point.z, 300.0);
    }

    #[test]
    fn contact_effect_sample_respects_quality_budget() {
        let (_, high) =
            contact_effect_sample(0.0, 0.0, 0.0, 40.0, ParticleQuality::High).expect("high");
        let (_, low) =
            contact_effect_sample(0.0, 0.0, 0.0, 40.0, ParticleQuality::Low).expect("low");
        assert!(low <= high);
        assert!(low <= 5);
        assert!(high <= 14);
        let (_, capped) = contact_effect_sample(0.0, 0.0, 0.0, 1.0e9, ParticleQuality::High)
            .expect("large finite speed");
        assert!(capped <= crate::particles::CONTACT_MAX_PARTICLES);
    }

    #[test]
    fn source_hash_hex_is_lowercase_two_digits_per_byte() {
        let mut hash = [0u8; 32];
        hash[0] = 0x00;
        hash[1] = 0x0a;
        hash[31] = 0xff;

        let hex = hex_source_hash(&hash);
        assert_eq!(hex.len(), 64);
        assert!(hex.starts_with("000a"));
        assert!(hex.ends_with("ff"));
        assert_eq!(&hex[2..4], "0a");
        assert!(hex[4..62].chars().all(|ch| ch == '0'));
        assert_eq!(hex_source_hash(&[0xab; 32]), "ab".repeat(32));
    }

    fn grid_spawn(name: &str, position: [f32; 3]) -> SpawnPoint {
        SpawnPoint {
            name: String::from(name),
            position,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn grid_race() -> RaceData {
        RaceData {
            version: RACE_DATA_VERSION,
            layout: Layout {
                layout_id: String::from("grid"),
                closed: true,
                direction: LayoutDirection::Forward,
                points: vec![
                    [0.0, 0.0, 0.0],
                    [10.0, 0.0, 0.0],
                    [10.0, 0.0, 10.0],
                    [0.0, 0.0, 10.0],
                ],
                half_width: 5.0,
            },
            start_finish: StartFinish {
                section_id: String::from("start"),
                fraction: 0.0,
                position: [0.0, 0.0, 0.0],
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            },
            sectors: vec![SectorSpec {
                name: String::from("sector_1"),
                start_fraction: 0.0,
                end_fraction: 1.0,
            }],
        }
    }

    fn grid_start() -> Vec<SpawnPoint> {
        vec![
            grid_spawn("grid_0", [0.0, 0.0, 2.0]),
            grid_spawn("grid_1", [1.0, 0.0, 2.5]),
            grid_spawn("grid_2", [2.0, 0.0, 3.0]),
        ]
    }

    fn square_point(progress: f32) -> Vec3 {
        let distance = progress * 40.0;
        if distance <= 10.0 {
            Vec3::new(distance, 0.0, 0.0)
        } else if distance <= 20.0 {
            Vec3::new(10.0, 0.0, distance - 10.0)
        } else if distance <= 30.0 {
            Vec3::new(10.0 - (distance - 20.0), 0.0, 10.0)
        } else {
            Vec3::new(0.0, 0.0, 10.0 - (distance - 30.0))
        }
    }

    fn test_physics() -> sim_types::CarPhysics {
        let suspension = SuspensionSpec {
            travel: 0.15,
            spring_rate: 55_000.0,
            damper_bump: 7_000.0,
            damper_rebound: 9_000.0,
            anti_roll: 18_000.0,
            ride_height: 0.34,
        };
        let tire = TireSpec {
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
        };
        let wheels = [
            ("FL", [-0.73, 0.34, -1.2125], true, true, false),
            ("FR", [0.73, 0.34, -1.2125], true, false, false),
            ("RL", [-0.73, 0.34, 1.2125], false, true, true),
            ("RR", [0.73, 0.34, 1.2125], false, false, true),
        ]
        .map(|(name, position, front, left, driven)| WheelPhysics {
            name: String::from(name),
            is_front: front,
            is_left: left,
            position,
            radius: 0.33,
            width: 0.225,
            steerable: front,
            driven,
            suspension: SuspensionSpec {
                anti_roll: if front { 18_000.0 } else { 8_000.0 },
                ..suspension
            },
            tire: TireSpec {
                friction_scale: if front { 1.0 } else { 1.05 },
                ..tire
            },
        });
        sim_types::CarPhysics {
            mass: 1_270.0,
            inertia: [650.0, 1_300.0, 450.0],
            center_of_gravity: [0.0, 0.40, 0.0],
            wheelbase: 2.425,
            track_width: [1.46, 1.46],
            wheels,
            engine: EngineSpec {
                idle_rpm: 900.0,
                redline_rpm: 8_000.0,
                torque_curve: vec![
                    TorquePoint {
                        rpm: 1_000.0,
                        torque_nm: 180.0,
                    },
                    TorquePoint {
                        rpm: 4_500.0,
                        torque_nm: 314.0,
                    },
                    TorquePoint {
                        rpm: 7_500.0,
                        torque_nm: 250.0,
                    },
                ],
            },
            drivetrain: DrivetrainSpec {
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
        }
    }

    fn test_collider() -> TrackCollider {
        let collision = TrackCollision {
            vertices: vec![
                [-500.0, 0.0, -500.0],
                [-500.0, 0.0, 500.0],
                [500.0, 0.0, 500.0],
                [500.0, 0.0, -500.0],
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            surface_ids: vec![0, 0],
            bounds: Aabb {
                min: [-500.0, 0.0, -500.0],
                max: [500.0, 0.0, 500.0],
            },
        };
        let metadata = TrackMetadata {
            name: String::from("test"),
            length: 40.0,
            spawns: Vec::new(),
            start_grid: Vec::new(),
            pit_boxes: Vec::new(),
            cameras: Vec::new(),
            sectors: Vec::new(),
            surfaces: vec![SurfaceSpec {
                id: 0,
                name: String::from("asphalt"),
                friction: 1.0,
                roughness: 0.0,
            }],
        };
        TrackCollider::from_collision(&collision, &metadata)
    }

    #[test]
    fn race_grid_placement_parks_vehicle_at_slot_and_arms_tracker() {
        let race = grid_race();
        let start_grid = grid_start();
        let mut tracker = RaceTracker::new(&race);
        let mut vehicle = Vehicle::new(test_physics(), test_collider(), &start_grid[2]);
        place_vehicle_on_race_grid(&mut vehicle, &mut tracker, &start_grid[0]);

        let grid = &start_grid[0];
        // telemetry() reports this same `vehicle.state.position`.
        assert!((vehicle.state.position.x - grid.position[0]).abs() < 0.2);
        assert!((vehicle.state.position.z - grid.position[2]).abs() < 0.2);

        let state = race_state_value(Some(&tracker));
        assert_eq!(state["available"], serde_json::Value::Bool(true));
        assert_eq!(state["lap"], serde_json::json!(1));
        assert_eq!(state["started"], serde_json::Value::Bool(false));
        let progress = state["progress"].as_f64().expect("grid progress");
        assert!((progress - 0.95).abs() < 0.05, "grid progress {progress}");
    }

    #[test]
    fn start_grid_placement_parks_vehicle_at_slot() {
        let start_grid = grid_start();
        let mut vehicle = Vehicle::new(test_physics(), test_collider(), &start_grid[1]);
        place_vehicle_on_standard_grid(&mut vehicle, &start_grid[2]);

        let grid = &start_grid[2];
        assert!((vehicle.state.position.x - grid.position[0]).abs() < 0.2);
        assert!((vehicle.state.position.z - grid.position[2]).abs() < 0.2);
    }

    #[test]
    fn empty_start_grid_falls_back_and_out_of_range_is_invalid() {
        let start_grid = grid_start();
        match resolve_start_slot(&start_grid, 1) {
            StartSlot::Place(spawn) => assert_eq!(spawn.name, "grid_1"),
            _ => panic!("expected the authored slot"),
        }
        assert!(matches!(resolve_start_slot(&[], 0), StartSlot::Fallback));
        assert!(matches!(
            resolve_start_slot(&start_grid, start_grid.len()),
            StartSlot::Invalid
        ));
    }

    #[test]
    fn oriented_race_spawn_clamps_wide_slot_and_follows_layout_tangent() {
        let race = grid_race();
        let tracker = RaceTracker::new(&race);
        let wide = grid_spawn("wide", [5.0, 1.0, 4.5]);
        let spawn = oriented_race_spawn(&tracker, &wide);

        assert!((spawn.position[0] - 5.0).abs() < 1e-4);
        assert!((spawn.position[1] - 1.0).abs() < 1e-4, "y is preserved");
        assert!(
            (spawn.position[2] - sim_core::GRID_MAX_LATERAL).abs() < 1e-4,
            "lateral offset is clamped: {:?}",
            spawn.position
        );

        let forward = spawn_rotation(&spawn) * Vec3::NEG_Z;
        assert!(
            (forward - Vec3::X).length() < 1e-4,
            "heading follows the layout tangent: {forward:?}"
        );
    }

    #[test]
    fn race_grid_placement_arms_first_forward_crossing() {
        let race = grid_race();
        let start_grid = grid_start();
        let mut tracker = RaceTracker::new(&race);
        let mut vehicle = Vehicle::new(test_physics(), test_collider(), &start_grid[0]);
        place_vehicle_on_race_grid(&mut vehicle, &mut tracker, &start_grid[0]);
        assert!(!tracker.state().started);

        tracker.update(square_point(0.98), 600);
        let first = tracker.update(square_point(0.02), 601);
        assert!(first.started);
        assert_eq!(first.lap, 1);

        tracker.update(square_point(0.5), 700);
        tracker.update(square_point(0.98), 800);
        let second = tracker.update(square_point(0.02), 900);
        assert_eq!(second.lap, 2);
    }

    #[test]
    fn shadow_decal_yaw_matches_car_heading() {
        assert!(shadow_decal_yaw(Vec3::NEG_Z).abs() < 1e-6);
        assert!((shadow_decal_yaw(Vec3::NEG_X) - FRAC_PI_2).abs() < 1e-6);
        assert!((shadow_decal_yaw(Vec3::X) + FRAC_PI_2).abs() < 1e-6);
        assert!((shadow_decal_yaw(Vec3::Z).abs() - std::f32::consts::PI).abs() < 1e-6);

        for angle in [-2.5, -1.0, 0.0, 0.7, 2.8] {
            let car = Quat::from_rotation_y(angle);
            let forward = car * Vec3::NEG_Z;
            let decal = Quat::from_rotation_y(shadow_decal_yaw(forward));
            assert!((decal * Vec3::NEG_Z - forward).length() < 1e-5);
            assert!((decal * Vec3::X - car * Vec3::X).length() < 1e-5);
        }
    }

    #[test]
    fn camera_step_dt_snaps_first_frame_and_clamps_elapsed() {
        assert_eq!(camera_step_dt(None, 12.5), 0.0);
        assert!((camera_step_dt(Some(1.0), 1.016) - 0.016).abs() < 1e-6);
        assert_eq!(camera_step_dt(Some(1.0), 5.0), 0.05);
        assert_eq!(camera_step_dt(Some(2.0), 1.0), 0.0);
    }

    #[test]
    fn drive_paint_hints_cover_the_per_slot_paintable_matrix() {
        assert_eq!(
            drive_paint_hints(&[true, true, true, true], None),
            vec![false, true, true, true],
            "paintable without explicit paint keeps the local factory livery but paints AI"
        );
        assert_eq!(
            drive_paint_hints(&[true, true, true, true], Some(3)),
            vec![true; 4],
            "paintable with explicit paint paints the local and every AI slot"
        );
        assert_eq!(
            drive_paint_hints(&[true, false, true, false], None),
            vec![false, false, true, false],
            "only paintable AI slots receive palette colours"
        );
        assert_eq!(
            drive_paint_hints(&[true, false, true, false], Some(3)),
            vec![true, false, true, false],
            "explicit paint never colours a non-paintable slot"
        );
        assert_eq!(drive_paint_hints(&[false], None), vec![false]);
        assert_eq!(drive_paint_hints(&[false], Some(3)), vec![false]);
        assert!(drive_paint_hints(&[], None).is_empty());
    }

    #[test]
    fn dedupe_slot_keys_reuses_identical_packs_in_slot_order() {
        let car_a = ("car-a".to_string(), [1; 32]);
        let car_b = ("car-b".to_string(), [2; 32]);
        let keys = vec![
            car_a.clone(),
            car_b.clone(),
            car_a.clone(),
            car_b.clone(),
            car_a.clone(),
        ];
        let (slots, unique_sources) = dedupe_slot_keys(&keys);
        assert_eq!(unique_sources, vec![0, 1]);
        assert_eq!(slots, vec![0, 1, 0, 1, 0]);

        let same_id_new_hash = vec![
            ("car-a".to_string(), [1; 32]),
            ("car-a".to_string(), [9; 32]),
        ];
        let (slots, unique_sources) = dedupe_slot_keys(&same_id_new_hash);
        assert_eq!(unique_sources, vec![0, 1]);
        assert_eq!(slots, vec![0, 1]);
    }

    #[test]
    fn drive_viewer_accepts_a_ten_car_field() {
        assert_eq!(MAX_REMOTE_SLOTS, 9);
        assert_eq!(MAX_DRIVE_RIGS, 10);
        assert_eq!(clamp_remote_slots(None), 0);
        assert_eq!(clamp_remote_slots(Some(0)), 0);
        assert_eq!(clamp_remote_slots(Some(7)), 7);
        assert_eq!(clamp_remote_slots(Some(9)), MAX_REMOTE_SLOTS);
        assert_eq!(
            clamp_remote_slots(Some(10)),
            MAX_REMOTE_SLOTS,
            "a 10-car field keeps 9 remote slots after the local driver"
        );
        assert_eq!(1 + clamp_remote_slots(Some(usize::MAX)), MAX_DRIVE_RIGS);
    }

    fn test_vehicle_state(position: Vec3, rotation: Quat) -> VehicleState {
        VehicleState {
            position,
            rotation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            wheels: [WheelState::default(); 4],
            engine_rpm: 0.0,
            gear: 1,
            steering_rack_torque: 0.0,
            tick: 0,
        }
    }

    #[test]
    fn spectator_camera_uses_remote_pose_until_cleared() {
        let local = (Vec3::new(1.0, 0.0, 2.0), Quat::from_rotation_y(0.25));
        let remote_position = Vec3::new(30.0, 1.0, -12.0);
        let remote_rotation = Quat::from_rotation_y(std::f32::consts::PI);
        let remote_states = [
            None,
            Some(test_vehicle_state(remote_position, remote_rotation)),
        ];

        // Setting the spectator slot selects the remote pose once available.
        let (position, rotation) = resolve_camera_pose(local, Some(1), 0, &remote_states);
        assert_eq!(position, remote_position);
        assert!((rotation * Vec3::NEG_Z - remote_rotation * Vec3::NEG_Z).length() < 1e-5);

        // A slot without a remote state falls back to the local pose.
        let (position, _) = resolve_camera_pose(local, Some(2), 0, &remote_states);
        assert_eq!(position, local.0);

        // Clearing the spectator slot returns to the local pose.
        let (position, _) = resolve_camera_pose(local, None, 0, &remote_states);
        assert_eq!(position, local.0);
    }

    #[test]
    fn collision_debug_box_emits_twelve_edges_centred_on_offset() {
        let state = test_vehicle_state(Vec3::ZERO, Quat::IDENTITY);
        let collision = CollisionBox {
            half_width: 0.5,
            half_length: 3.0,
            center_x: 1.0,
            center_z: 2.0,
        };
        let mut lines = Vec::new();
        append_collision_debug_box(&mut lines, &state, collision);
        assert_eq!(lines.len(), COLLISION_DEBUG_EDGES * 2);

        let (mut x_min, mut x_max) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut y_min, mut y_max) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut z_min, mut z_max) = (f32::INFINITY, f32::NEG_INFINITY);
        for vertex in &lines {
            let [x, y, z] = vertex.position;
            x_min = x_min.min(x);
            x_max = x_max.max(x);
            y_min = y_min.min(y);
            y_max = y_max.max(y);
            z_min = z_min.min(z);
            z_max = z_max.max(z);
        }

        assert!(((x_min + x_max) * 0.5 - collision.center_x).abs() < 1e-5);
        assert!(((z_min + z_max) * 0.5 - collision.center_z).abs() < 1e-5);
        assert!((x_max - x_min - collision.half_width * 2.0).abs() < 1e-5);
        assert!((z_max - z_min - collision.half_length * 2.0).abs() < 1e-5);
        assert!((y_min - COLLISION_DEBUG_BOTTOM).abs() < 1e-5);
        assert!((y_max - COLLISION_DEBUG_TOP).abs() < 1e-5);
    }

    #[test]
    fn collision_fill_mesh_is_a_hidden_transparent_overlay() {
        assert_eq!(COLLISION_FILL_ALPHA, 0.22);
        let alpha = collision_fill_alpha();
        assert!((0.0..=1.0).contains(&alpha));
        assert!((alpha - 0.22).abs() < 1e-6);

        let mesh = collision_fill_mesh();
        assert_eq!(mesh.name, COLLISION_FILL_MESH_NAME);
        assert_eq!(mesh.alpha, alpha);
        assert!(mesh.alpha < 0.999, "must draw through transparent pipeline");
        assert!(mesh.outline.is_none());
        assert!(mesh.texture.is_none());
        assert!(!mesh.casts_static_shadow);
        assert!(!mesh.casts_dynamic_shadow);
        assert!(!mesh.is_decal);
        assert!(!mesh.racing_line);
        assert!(!mesh.foliage);
        assert!(!mesh.billboard);
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        for vertex in &mesh.vertices {
            assert!(vertex.color[1] > vertex.color[0]);
            assert!(vertex.color[1] > vertex.color[2]);
        }

        let flags = CollisionOverlayFlags::default();
        assert!(!flags.wireframe);
        assert!(!flags.fill);
        let state = test_vehicle_state(Vec3::ZERO, Quat::IDENTITY);
        let collision = CollisionBox {
            half_width: 0.5,
            half_length: 2.0,
            center_x: 0.0,
            center_z: 0.0,
        };
        let mut sink = RecordingSink::default();
        update_collision_fill_overlay(&mut sink, Some(9), flags.fill, &state, collision);
        assert_eq!(sink.visible.get(&9), Some(&false));
        assert!(!sink.model.contains_key(&9));
    }

    #[test]
    fn collision_fill_toggle_shows_and_hides_mesh() {
        let state = test_vehicle_state(Vec3::new(1.0, 0.0, 2.0), Quat::IDENTITY);
        let collision = CollisionBox {
            half_width: 0.6,
            half_length: 2.1,
            center_x: 0.1,
            center_z: -0.2,
        };
        let mut sink = RecordingSink::default();
        update_collision_fill_overlay(&mut sink, Some(4), true, &state, collision);
        assert_eq!(sink.visible.get(&4), Some(&true));
        assert!(sink.model.contains_key(&4));

        update_collision_fill_overlay(&mut sink, Some(4), false, &state, collision);
        assert_eq!(sink.visible.get(&4), Some(&false));
    }

    #[test]
    fn collision_overlay_json_shape_and_values() {
        let value: serde_json::Value =
            serde_json::from_str(&collision_overlay_json(true, false, collision_fill_alpha()))
                .expect("parse collision overlay");
        assert_eq!(value["wireframe"], serde_json::json!(true));
        assert_eq!(value["fill"], serde_json::json!(false));
        assert!((value["fillAlpha"].as_f64().expect("fillAlpha") - 0.22).abs() < 1e-6);
        assert!(value.get("fill_alpha").is_none());
        assert_eq!(value.as_object().expect("overlay object").len(), 3);

        let defaults: serde_json::Value =
            serde_json::from_str(&collision_overlay_json(false, true, collision_fill_alpha()))
                .expect("parse default collision overlay");
        assert_eq!(defaults["wireframe"], serde_json::json!(false));
        assert_eq!(defaults["fill"], serde_json::json!(true));
    }

    #[test]
    fn collision_fill_model_follows_pose_and_box_updates() {
        let collision = CollisionBox {
            half_width: 0.5,
            half_length: 3.0,
            center_x: 1.0,
            center_z: 2.0,
        };
        let unit_corners: Vec<Vec3> = (-1..=1)
            .step_by(2)
            .flat_map(|x| {
                (-1..=1).step_by(2).flat_map(move |y| {
                    (-1..=1)
                        .step_by(2)
                        .map(move |z| Vec3::new(x as f32 * 0.5, y as f32 * 0.5, z as f32 * 0.5))
                })
            })
            .collect();
        let assert_matches_wireframe = |state: &VehicleState, collision: CollisionBox| {
            let mut lines = Vec::new();
            append_collision_debug_box(&mut lines, state, collision);
            let wire_points: Vec<Vec3> = lines
                .iter()
                .map(|vertex| Vec3::from_array(vertex.position))
                .collect();
            let model = collision_fill_model(state, collision);
            for corner in &unit_corners {
                let world = model.transform_point3(*corner);
                assert!(
                    wire_points
                        .iter()
                        .any(|point| (*point - world).length() < 1e-4),
                    "fill corner {world:?} must match a wireframe corner"
                );
            }
        };

        let state = test_vehicle_state(Vec3::new(4.0, 0.5, -3.0), Quat::from_rotation_y(0.7));
        assert_matches_wireframe(&state, collision);
        let first_model = collision_fill_model(&state, collision);

        let moved = test_vehicle_state(Vec3::new(-6.0, 1.0, 5.0), Quat::from_rotation_y(-1.1));
        let resized = CollisionBox {
            half_width: 0.9,
            half_length: 2.2,
            center_x: -0.3,
            center_z: 0.4,
        };
        assert_matches_wireframe(&moved, resized);
        let second_model = collision_fill_model(&moved, resized);
        assert_ne!(first_model, second_model);
    }
    fn test_garage_bay(car_id: &str, paint: usize, recolorable: bool) -> GarageBay {
        GarageBay {
            wheels: Vec::new(),
            camera: Camera {
                eye: [0.0; 3],
                target: [0.0; 3],
                fov_y: 1.0,
            },
            name: "Bay 1".to_string(),
            car_id: car_id.to_string(),
            car: serde_json::Value::Null,
            loaded: false,
            color: [0.0; 3],
            color_name: "",
            paint,
            recolorable,
            body_mesh_index: 0,
            original_body: None,
            original_body_texture: None,
            decal_mesh_index: None,
            decal_center: [0.0; 3],
            decal_yaw: 0.0,
            decal_width: 1.0,
            decal_length: 1.0,
            decal_ground_y: 0.0,
        }
    }

    #[test]
    fn bay_paint_name_resolves_the_bay_cars_palette_and_factory_livery() {
        assert_eq!(
            bay_paint_name(&test_garage_bay("renault-clio-cup", 0, true)),
            "Glacier White"
        );
        assert_eq!(
            bay_paint_name(&test_garage_bay("renault-clio-cup", 1, true)),
            "Liquid Yellow"
        );
        assert_eq!(
            bay_paint_name(&test_garage_bay("renault-clio-cup", 7, true)),
            "Flamme Red"
        );
        assert_eq!(
            bay_paint_name(&test_garage_bay("lotus-3-eleven", 12, true)),
            "Monaco White"
        );
        assert_eq!(
            bay_paint_name(&test_garage_bay("sc-deckard-conejo", 1, false)),
            "Factory livery"
        );
        assert_eq!(
            bay_paint_name(&test_garage_bay("unknown-car", 2, true)),
            "Yellow"
        );
    }

    #[test]
    fn paint_options_json_reports_curated_and_fallback_palettes() {
        let clio: serde_json::Value =
            serde_json::from_str(&paint_options_json(palette_for("renault-clio-cup")))
                .expect("paint options json");
        let clio = clio.as_array().expect("paint options array");
        assert_eq!(clio.len(), 5);
        assert_eq!(clio[0]["index"], serde_json::json!(0));
        assert_eq!(clio[0]["name"], serde_json::json!("Glacier White"));
        assert_eq!(clio[4]["index"], serde_json::json!(4));
        assert_eq!(clio[4]["name"], serde_json::json!("Platine Grey"));

        let fallback: serde_json::Value =
            serde_json::from_str(&paint_options_json(FALLBACK_PALETTE))
                .expect("fallback paint options json");
        let fallback = fallback.as_array().expect("fallback paint options array");
        assert_eq!(fallback.len(), 10);
        assert_eq!(fallback[2]["name"], serde_json::json!("Yellow"));
    }
}
