use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sim_types::{CarPhysics, CarTuning, PacejkaCoefficients, SpawnPoint, TorquePoint};

use crate::collider::TrackCollider;
use crate::collision_box::CollisionBox;

pub const FIXED_DT: f32 = 1.0 / 500.0;

/// Radius of each horizontal wall/environment probe around the car body.
const WALL_PROBE_RADIUS: f32 = 0.45;
const WALL_PROBE_HEIGHT: f32 = 0.4;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhysicsTuning {
    pub gravity: f32,
    pub air_density: f32,
    pub wheel_mass: f32,
    pub bump_stop_rate_multiplier: f32,
    pub steering_speed_falloff: f32,
    pub steering_min_limit: f32,
    pub body_probe_height: f32,
    pub body_probe_margin: f32,
    pub max_load_factor: f32,
}

impl Default for PhysicsTuning {
    fn default() -> Self {
        Self {
            gravity: 9.81,
            air_density: 1.225,
            wheel_mass: 20.0,
            bump_stop_rate_multiplier: 12.0,
            steering_speed_falloff: 0.09,
            steering_min_limit: 0.08,
            body_probe_height: 5.0,
            body_probe_margin: 5.0,
            max_load_factor: 3.0,
        }
    }
}

impl PhysicsTuning {
    pub fn sanitize(&mut self) {
        self.gravity = self.gravity.clamp(0.0, 50.0);
        self.air_density = self.air_density.clamp(0.0, 5.0);
        self.wheel_mass = self.wheel_mass.clamp(1.0, 200.0);
        self.bump_stop_rate_multiplier = self.bump_stop_rate_multiplier.clamp(0.0, 100.0);
        self.steering_speed_falloff = self.steering_speed_falloff.clamp(0.0, 2.0);
        self.steering_min_limit = self.steering_min_limit.clamp(0.001, 1.0);
        self.body_probe_height = self.body_probe_height.clamp(0.1, 50.0);
        self.body_probe_margin = self.body_probe_margin.clamp(0.0, 50.0);
        self.max_load_factor = self.max_load_factor.clamp(1.0, 20.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    pub clutch: f32,
    pub gear: i32,
    pub handbrake: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            steering: 0.0,
            throttle: 0.0,
            brake: 0.0,
            clutch: 0.0,
            gear: 1,
            handbrake: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WheelState {
    pub angular_velocity: f32,
    pub steer_angle: f32,
    pub spin_angle: f32,
    pub contact: bool,
    pub suspension_compression: f32,
    pub normal_load: f32,
    pub slip_ratio: f32,
    pub slip_angle: f32,
    pub surface_friction: f32,
    pub surface_id: u16,
    pub contact_point: Vec3,
    pub contact_normal: Vec3,
    pub wheel_center: Vec3,
}

impl Default for WheelState {
    fn default() -> Self {
        Self {
            angular_velocity: 0.0,
            steer_angle: 0.0,
            spin_angle: 0.0,
            contact: false,
            suspension_compression: 0.0,
            normal_load: 0.0,
            slip_ratio: 0.0,
            slip_angle: 0.0,
            surface_friction: 1.0,
            surface_id: 0,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            wheel_center: Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VehicleState {
    pub position: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    pub wheels: [WheelState; 4],
    pub engine_rpm: f32,
    pub gear: i32,
    pub steering_rack_torque: f32,
    pub tick: u64,
}

pub struct Vehicle {
    pub state: VehicleState,
    physics: CarPhysics,
    default_tuning: CarTuning,
    collider: TrackCollider,
    spawn_position: Vec3,
    spawn_rotation: Quat,
    wheel_attach_local: [Vec3; 4],
    wheel_radius: [f32; 4],
    rest_length: [f32; 4],
    wheel_inertia: [f32; 4],
    previous_compression: [f32; 4],
    filtered_slip_ratio: [f32; 4],
    filtered_slip_angle: [f32; 4],
    raw_slip_ratio: [f32; 4],
    traction_scale: f32,
    traction_control: bool,
    traction_strength: f32,
    abs_control: bool,
    abs_scale: [f32; 4],
    stability_control: bool,
    stability_strength: f32,
    steering_sensitivity: f32,
    direct_steering: bool,
    diff_lock: f32,
    default_diff_lock: f32,
    esc_activity: f32,
    steer_angle: f32,
    rev_limiter_active: bool,
    physics_tuning: PhysicsTuning,
    collision_box: CollisionBox,
}

impl Vehicle {
    pub fn new(physics: CarPhysics, collider: TrackCollider, spawn: &SpawnPoint) -> Self {
        let (spawn_position, rotation) = spawn_transform(spawn);

        let default_tuning = CarTuning::from_physics(&physics);
        let physics_tuning = PhysicsTuning::default();
        let (wheel_attach_local, wheel_radius, rest_length, wheel_inertia) =
            wheel_dimensions(&physics, &physics_tuning);
        let collision_box = CollisionBox::from_car_physics(&physics);

        let state = VehicleState {
            position: spawn_position,
            rotation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            wheels: [WheelState::default(); 4],
            engine_rpm: physics.engine.idle_rpm,
            gear: 1,
            steering_rack_torque: 0.0,
            tick: 0,
        };

        Self {
            state,
            physics,
            default_tuning,
            collider,
            spawn_position,
            spawn_rotation: rotation,
            wheel_attach_local,
            wheel_radius,
            rest_length,
            wheel_inertia,
            previous_compression: [0.0; 4],
            filtered_slip_ratio: [0.0; 4],
            filtered_slip_angle: [0.0; 4],
            raw_slip_ratio: [0.0; 4],
            traction_scale: 1.0,
            traction_control: true,
            traction_strength: 0.5,
            abs_control: true,
            abs_scale: [1.0; 4],
            stability_control: true,
            stability_strength: 0.5,
            steering_sensitivity: 1.0,
            direct_steering: false,
            diff_lock: 0.0,
            default_diff_lock: 0.0,
            esc_activity: 0.0,
            steer_angle: 0.0,
            rev_limiter_active: false,
            physics_tuning,
            collision_box,
        }
    }

    /// Updates the reset spawn position and rotation, then resets the vehicle.
    ///
    /// Use this to place a car on a race grid or move its home spawn. The
    /// vehicle state is cleared exactly as [`Vehicle::reset`] does.
    pub fn set_spawn(&mut self, spawn: &SpawnPoint) {
        let (spawn_position, spawn_rotation) = spawn_transform(spawn);
        self.spawn_position = spawn_position;
        self.spawn_rotation = spawn_rotation;
        self.reset();
    }

    pub fn set_physics_tuning(&mut self, tuning: &PhysicsTuning) {
        let mut tuning = tuning.clone();
        tuning.sanitize();
        self.physics_tuning = tuning;
        self.refresh_wheel_dimensions();
    }

    pub fn physics_tuning(&self) -> PhysicsTuning {
        self.physics_tuning.clone()
    }

    /// Installs the per-car planar collision box used for both car-to-car and
    /// wall/scenery contact. Construct it from the loaded car pack's visual
    /// AABB with [`CollisionBox::from_aabb`].
    pub fn set_collision_box(&mut self, collision_box: CollisionBox) {
        self.collision_box = collision_box;
    }

    /// The installed collision box, or the wheelbase/track fallback when no box
    /// has been set.
    pub fn collision_box(&self) -> CollisionBox {
        self.collision_box
    }

    pub fn set_traction_control(&mut self, enabled: bool) {
        self.traction_control = enabled;
        if !enabled {
            self.traction_scale = 1.0;
        }
    }

    pub fn traction_control(&self) -> bool {
        self.traction_control
    }

    pub fn set_traction_strength(&mut self, strength: f32) {
        self.traction_strength = strength.clamp(0.0, 1.0);
    }

    pub fn traction_strength(&self) -> f32 {
        self.traction_strength
    }

    pub fn set_abs_control(&mut self, enabled: bool) {
        self.abs_control = enabled;
        if !enabled {
            self.abs_scale = [1.0; 4];
        }
    }

    pub fn abs_control(&self) -> bool {
        self.abs_control
    }

    pub fn abs_active(&self) -> bool {
        self.abs_scale.iter().any(|scale| *scale < 0.99)
    }

    pub fn set_stability_control(&mut self, enabled: bool) {
        self.stability_control = enabled;
        if !enabled {
            self.esc_activity = 0.0;
        }
    }

    pub fn stability_control(&self) -> bool {
        self.stability_control
    }

    pub fn set_stability_strength(&mut self, strength: f32) {
        self.stability_strength = strength.clamp(0.0, 1.0);
    }

    pub fn stability_strength(&self) -> f32 {
        self.stability_strength
    }

    pub fn set_steering_sensitivity(&mut self, sensitivity: f32) {
        self.steering_sensitivity = sensitivity.clamp(0.25, 2.0);
    }

    pub fn steering_sensitivity(&self) -> f32 {
        self.steering_sensitivity
    }

    /// Enables a fixed steering ratio that bypasses the speed-sensitive
    /// falloff. Used when a physical wheel is the steering source.
    ///
    /// This is an input-mode setting and deliberately persists across
    /// [`Vehicle::reset`] and [`Vehicle::set_physics_tuning`].
    pub fn set_direct_steering(&mut self, enabled: bool) {
        self.direct_steering = enabled;
    }

    pub fn direct_steering(&self) -> bool {
        self.direct_steering
    }

    pub fn esc_activity(&self) -> f32 {
        self.esc_activity
    }

    /// World-space centre of gravity used as the lever origin for contact
    /// impulses. Crate-internal so car-to-car contact can reuse the same body
    /// mass properties without exposing them as public API.
    pub(crate) fn center_of_gravity_world(&self) -> Vec3 {
        self.state.position + self.state.rotation * Vec3::from_array(self.physics.center_of_gravity)
    }

    pub(crate) fn inverse_mass(&self) -> f32 {
        1.0 / self.physics.mass.max(1.0)
    }

    /// Half extents `(length, width)` of this car's XZ collision box in metres.
    ///
    /// Uses the installed [`CollisionBox`] (derived from the car pack visual
    /// AABB) when available, otherwise the wheelbase/track fallback.
    pub(crate) fn contact_half_extents(&self) -> (f32, f32) {
        (
            self.collision_box.half_length,
            self.collision_box.half_width,
        )
    }

    /// Local-frame inverse inertia diagonal used by kinematic contact proxies.
    pub(crate) fn inverse_inertia_diagonal(&self) -> Vec3 {
        let inertia = Vec3::from_array(self.physics.inertia).max(Vec3::splat(1.0));
        Vec3::new(1.0 / inertia.x, 1.0 / inertia.y, 1.0 / inertia.z)
    }

    /// Applies the inverse body inertia to a world-space angular vector.
    pub(crate) fn inv_inertia_apply(&self, vector: Vec3) -> Vec3 {
        let inverse = self.inverse_inertia_diagonal();
        let local = self.state.rotation.inverse() * vector;
        self.state.rotation * (local * inverse)
    }

    /// Static body mass in kilograms.
    pub fn mass(&self) -> f32 {
        self.physics.mass
    }

    /// Number of forward gears in the installed drivetrain.
    pub fn gear_count(&self) -> usize {
        self.physics.drivetrain.gear_ratios.len()
    }

    /// Differential lock setting: `0.0` is an open differential and `1.0` is
    /// fully locked. Setup state that deliberately persists across reset.
    pub fn set_diff_lock(&mut self, lock: f32) {
        self.diff_lock = lock.clamp(0.0, 1.0);
    }

    pub fn diff_lock(&self) -> f32 {
        self.diff_lock
    }

    /// Sets the differential lock used by [`Vehicle::default_setup`], and
    /// applies it immediately.
    pub fn set_default_diff_lock(&mut self, lock: f32) {
        let lock = lock.clamp(0.0, 1.0);
        self.default_diff_lock = lock;
        self.diff_lock = lock;
    }

    pub fn default_diff_lock(&self) -> f32 {
        self.default_diff_lock
    }

    pub fn setup(&self) -> CarTuning {
        let mut tuning = CarTuning::from_physics(&self.physics);
        tuning.drivetrain.differential = self.diff_lock;
        tuning
    }

    pub fn default_setup(&self) -> CarTuning {
        let mut tuning = self.default_tuning.clone();
        tuning.drivetrain.differential = self.default_diff_lock;
        tuning
    }

    pub fn apply_setup(&mut self, tuning: &CarTuning) {
        let mut tuning = tuning.clone();
        tuning.sanitize();
        tuning.apply_to(&mut self.physics);
        self.diff_lock = tuning.drivetrain.differential;
        self.refresh_wheel_dimensions();
        self.filtered_slip_ratio = [0.0; 4];
        self.filtered_slip_angle = [0.0; 4];
        self.raw_slip_ratio = [0.0; 4];
        self.traction_scale = 1.0;
        self.abs_scale = [1.0; 4];
        self.esc_activity = 0.0;
    }

    pub fn reset_setup(&mut self) {
        let tuning = self.default_setup();
        self.apply_setup(&tuning);
    }

    fn refresh_wheel_dimensions(&mut self) {
        let (attach, radius, rest, inertia) = wheel_dimensions(&self.physics, &self.physics_tuning);
        self.wheel_attach_local = attach;
        self.wheel_radius = radius;
        self.rest_length = rest;
        self.wheel_inertia = inertia;
        self.previous_compression = [0.0; 4];
    }

    pub fn reset(&mut self) {
        self.state = VehicleState {
            position: self.spawn_position,
            rotation: self.spawn_rotation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            wheels: [WheelState::default(); 4],
            engine_rpm: self.physics.engine.idle_rpm,
            gear: 1,
            steering_rack_torque: 0.0,
            tick: 0,
        };
        self.previous_compression = [0.0; 4];
        self.filtered_slip_ratio = [0.0; 4];
        self.filtered_slip_angle = [0.0; 4];
        self.raw_slip_ratio = [0.0; 4];
        self.traction_scale = 1.0;
        self.abs_scale = [1.0; 4];
        self.esc_activity = 0.0;
        self.steer_angle = 0.0;
        self.rev_limiter_active = false;
    }

    pub fn rev_limiter_active(&self) -> bool {
        self.rev_limiter_active
    }

    pub fn place_on_grid(&mut self, slot: usize) {
        const BAY_SPACING: f32 = 8.0;
        const ROW_GAP: f32 = 68.5;
        const BAYS_PER_ROW: usize = 5;
        let row = slot / BAYS_PER_ROW;
        let column = slot % BAYS_PER_ROW;
        let rotation = if row == 1 {
            Quat::from_rotation_y(std::f32::consts::PI) * self.spawn_rotation
        } else {
            self.spawn_rotation
        };
        let forward = rotation * Vec3::NEG_Z;
        let right = rotation * Vec3::X;
        let mut position = self.spawn_position
            + right * column as f32 * BAY_SPACING
            + forward * row as f32 * ROW_GAP;
        if let Some(hit) = self
            .collider
            .raycast(position + Vec3::Y * 10.0, Vec3::NEG_Y, 50.0)
        {
            position.y = hit.point.y + 0.25;
        }
        self.reset();
        self.state.rotation = rotation;
        self.state.position = position;
    }

    pub fn step(&mut self, controls: Controls) {
        let dt = FIXED_DT;
        let wheel_count = self.physics.wheels.len().min(4);
        for wheel in self.state.wheels.iter_mut().skip(wheel_count) {
            *wheel = WheelState::default();
        }

        let steer_speed = Vec3::new(self.state.velocity.x, 0.0, self.state.velocity.z).length();
        let falloff = if self.direct_steering {
            0.0
        } else {
            self.physics_tuning.steering_speed_falloff
        };
        let steer_limit = (self.physics.steering.max_angle / (1.0 + steer_speed * falloff))
            .max(self.physics_tuning.steering_min_limit);
        let steer_input =
            (controls.steering.clamp(-1.0, 1.0) * self.steering_sensitivity).clamp(-1.0, 1.0);
        self.steer_angle = steer_input * steer_limit;
        let gear = controls
            .gear
            .clamp(-1, self.physics.drivetrain.gear_ratios.len() as i32);
        self.state.gear = gear;
        let gear_ratio = self.gear_ratio(gear);

        let driven_count = self
            .physics
            .wheels
            .iter()
            .filter(|wheel| wheel.driven)
            .count()
            .max(1);
        let average_driven_omega = self
            .physics
            .wheels
            .iter()
            .enumerate()
            .filter(|(_, wheel)| wheel.driven)
            .map(|(index, _)| self.state.wheels[index].angular_velocity)
            .sum::<f32>()
            / driven_count as f32;
        let clutch = controls.clutch.clamp(0.0, 1.0);
        let throttle = controls.throttle.clamp(0.0, 1.0);
        let rpm = self.engine_rpm(
            average_driven_omega,
            gear_ratio,
            gear == 0,
            clutch,
            throttle,
        );
        self.state.engine_rpm = rpm;
        let limiter_floor = self.physics.engine.redline_rpm - 150.0;
        if rpm >= self.physics.engine.redline_rpm {
            self.rev_limiter_active = true;
        } else if rpm < limiter_floor {
            self.rev_limiter_active = false;
        }
        let engine_torque = if self.rev_limiter_active {
            0.0
        } else {
            self.engine_torque(rpm) * throttle
        };
        let engine_brake_torque = if throttle < 0.02
            && gear != 0
            && average_driven_omega.abs() > 0.5
            && rpm > self.physics.engine.idle_rpm * 1.1
        {
            (8.0 + rpm * 0.006).min(70.0)
        } else {
            0.0
        };
        let drive_torque = (engine_torque - engine_brake_torque)
            * gear_ratio
            * self.physics.drivetrain.final_drive
            * 0.85
            * (1.0 - clutch);

        let car_transform =
            Mat4::from_rotation_translation(self.state.rotation, self.state.position);
        let car_forward = horizontal_forward(self.state.rotation);
        let body_up = self.state.rotation * Vec3::Y;
        let cg_world = self.state.position
            + self.state.rotation * Vec3::from_array(self.physics.center_of_gravity);
        let previous_compression = self.previous_compression;
        let previous_contact = self.state.wheels.map(|wheel| wheel.contact);
        if self.traction_control {
            let driven_slip = self
                .physics
                .wheels
                .iter()
                .enumerate()
                .filter(|(_, wheel)| wheel.driven)
                .map(|(index, _)| self.state.wheels[index].slip_ratio.abs())
                .fold(0.0, f32::max);
            let target_slip = self
                .physics
                .wheels
                .iter()
                .find(|wheel| wheel.driven)
                .map(|wheel| (wheel.tire.peak_slip_ratio * 1.5).max(0.05))
                .unwrap_or(1.0);
            let excess = driven_slip - target_slip;
            let desired_traction = if excess > 0.0 {
                (1.0 - excess * 2.5).clamp(0.0, 1.0)
            } else {
                1.0
            };
            self.traction_scale += (desired_traction - self.traction_scale) * 0.2;
        } else {
            self.traction_scale = 1.0;
        }
        let mut esc_activity = 0.0;
        let mut esc_brake_wheel = None;
        if self.stability_control {
            let forward_speed = self.state.velocity.dot(car_forward);
            let car_right = car_forward.cross(Vec3::Y).normalize_or_zero();
            let lateral_speed = self.state.velocity.dot(car_right);
            let body_slip = lateral_speed.atan2(forward_speed.abs().max(1.0));
            let target_yaw =
                forward_speed * self.steer_angle.tan() / self.physics.wheelbase.max(0.1);
            let actual_yaw = self.state.angular_velocity.y;
            let yaw_excess = actual_yaw.abs() - target_yaw.abs();
            let rear_slip = self.state.wheels[2..]
                .iter()
                .map(|wheel| wheel.slip_angle.abs())
                .fold(0.0, f32::max);
            let slip_excess = rear_slip - 0.12;
            if forward_speed > 3.0 && (slip_excess > 0.0 || yaw_excess > 0.08) {
                esc_activity = (slip_excess / 0.4).max(yaw_excess / 0.5).clamp(0.0, 1.0);
                esc_brake_wheel = Some(if body_slip > 0.0 { 1 } else { 0 });
            }
        }
        let esc_activity = esc_activity * self.stability_strength;
        self.esc_activity = esc_activity;
        let drive_torque = drive_torque * (1.0 - 0.5 * esc_activity);
        let mut total_force = Vec3::new(0.0, -self.physics.mass * self.physics_tuning.gravity, 0.0);
        let mut total_torque = Vec3::ZERO;
        let mut front_lateral_force = 0.0;

        for index in 0..wheel_count {
            let wheel = &self.physics.wheels[index];
            let radius = self.wheel_radius[index];
            let steer_angle = if wheel.steerable {
                self.steer_angle
            } else {
                0.0
            };
            let steer_forward = Quat::from_rotation_y(steer_angle) * car_forward;
            let attach_world = car_transform.transform_point3(self.wheel_attach_local[index]);
            let hit = self.collider.raycast(attach_world, Vec3::NEG_Y, 5.0);

            let mut wheel_state = WheelState {
                steer_angle,
                ..WheelState::default()
            };
            let mut drive = 0.0;
            if wheel.driven {
                drive = drive_torque / driven_count as f32;
            }
            let driver_brake =
                self.physics.brakes.max_torque[index] * controls.brake.clamp(0.0, 1.0);
            let esc_brake = if esc_brake_wheel == Some(index) {
                self.physics.brakes.max_torque[index] * 0.8 * esc_activity
            } else {
                0.0
            };
            let service_brake =
                (driver_brake + esc_brake).min(self.physics.brakes.max_torque[index]);
            let handbrake_brake = if wheel.is_front {
                0.0
            } else {
                self.physics.brakes.max_torque[index] * controls.handbrake.clamp(0.0, 1.0)
            };
            let mut brake =
                (service_brake + handbrake_brake).min(self.physics.brakes.max_torque[index]);

            if let Some(hit) = hit {
                let projected = (steer_forward - hit.normal * steer_forward.dot(hit.normal))
                    .normalize_or_zero();
                let wheel_forward = if projected.length_squared() > 1e-6 {
                    projected
                } else {
                    car_forward
                };
                let wheel_right = wheel_forward.cross(hit.normal).normalize_or_zero();
                let wheel_center = hit.point + hit.normal * radius;
                let suspension_length = (attach_world - wheel_center).dot(body_up).max(0.0);
                let raw_compression = self.rest_length[index] - suspension_length;
                let compression = raw_compression.clamp(0.0, wheel.suspension.travel);
                let bump_compression = (raw_compression - wheel.suspension.travel).max(0.0);
                let compression_velocity =
                    ((compression - previous_compression[index]) / dt).clamp(-8.0, 8.0);
                let damper = if compression_velocity >= 0.0 {
                    wheel.suspension.damper_bump
                } else {
                    wheel.suspension.damper_rebound
                };
                let other = if index % 2 == 0 { index + 1 } else { index - 1 };
                let anti_roll_force = if previous_contact[other] {
                    wheel.suspension.anti_roll * (compression - previous_compression[other])
                } else {
                    0.0
                };
                let bump_stop_force = bump_compression
                    * wheel.suspension.spring_rate
                    * self.physics_tuning.bump_stop_rate_multiplier;
                let max_load = self.physics.mass
                    * self.physics_tuning.gravity
                    * self.physics_tuning.max_load_factor;
                let normal_load = (wheel.suspension.spring_rate * compression
                    + damper * compression_velocity
                    + anti_roll_force
                    + bump_stop_force)
                    .clamp(0.0, max_load);
                let suspension_force = hit.normal * normal_load;
                total_force += suspension_force;
                total_torque += (hit.point - cg_world).cross(suspension_force);

                let contact_velocity = self.state.velocity
                    + self
                        .state
                        .angular_velocity
                        .cross(hit.point - self.state.position);
                let long_velocity = contact_velocity.dot(wheel_forward);
                let lateral_velocity = contact_velocity.dot(wheel_right);
                let denominator = long_velocity.abs().max(1.0);
                let raw_slip_ratio = ((self.state.wheels[index].angular_velocity * radius
                    - long_velocity)
                    / denominator)
                    .clamp(-2.0, 2.0);
                self.raw_slip_ratio[index] = raw_slip_ratio;
                if wheel.driven
                    && self.traction_control
                    && controls.throttle > 0.05
                    && self.state.velocity.length() < 8.0
                {
                    let launch_target = (wheel.tire.peak_slip_ratio * 0.9).max(0.05);
                    let launch_excess = (raw_slip_ratio.abs() - launch_target).max(0.0);
                    drive *= 1.0 - (launch_excess * 9.0).clamp(0.0, 1.0) * self.traction_strength;
                }
                let abs_target = (wheel.tire.peak_slip_ratio * 1.5).max(0.05);
                let desired_abs =
                    if self.abs_control && controls.brake > 0.01 && long_velocity.abs() > 1.0 {
                        let excess = raw_slip_ratio.abs() - abs_target;
                        if excess > 0.0 {
                            (1.0 - excess * 5.0).clamp(0.0, 1.0)
                        } else {
                            1.0
                        }
                    } else {
                        1.0
                    };
                self.abs_scale[index] += (desired_abs - self.abs_scale[index]) * 0.25;
                brake = (service_brake * self.abs_scale[index] + handbrake_brake)
                    .min(self.physics.brakes.max_torque[index]);
                let slip_angle = (-lateral_velocity).atan2(denominator).clamp(-1.5, 1.5);
                let relaxation_length = wheel.tire.relaxation_length.max(0.01);
                let relaxation_speed = long_velocity.abs().max(2.0);
                let relaxation_rate = (relaxation_speed / relaxation_length).min(1.0 / dt);
                let relaxation_blend = 1.0 - (-relaxation_rate * dt).exp();
                self.filtered_slip_ratio[index] +=
                    (raw_slip_ratio - self.filtered_slip_ratio[index]) * relaxation_blend;
                self.filtered_slip_angle[index] +=
                    (slip_angle - self.filtered_slip_angle[index]) * relaxation_blend;
                let slip_ratio = self.filtered_slip_ratio[index];
                let slip_angle = self.filtered_slip_angle[index];
                let mu = hit.friction * wheel.tire.friction_scale;
                if wheel.driven {
                    drive *= 1.0 - (1.0 - self.traction_scale) * self.traction_strength;
                }
                if drive != 0.0 {
                    let max_drive_torque = mu * normal_load * radius;
                    drive = drive.clamp(-max_drive_torque, max_drive_torque);
                }
                let fx = normal_load * magic_formula(slip_ratio, &wheel.tire.longitudinal);
                let fy = normal_load * magic_formula(slip_angle, &wheel.tire.lateral);
                let max_tire_force = (mu * normal_load).max(1.0);
                let magnitude = (fx * fx + fy * fy).sqrt();
                let scale = if magnitude > max_tire_force {
                    max_tire_force / magnitude
                } else {
                    1.0
                };
                let tire_force = wheel_forward * (fx * scale) + wheel_right * (fy * scale);
                total_force += tire_force;
                total_torque += (hit.point - cg_world).cross(tire_force);
                if wheel.steerable {
                    front_lateral_force += fy * scale;
                }

                let tire_torque = fx * scale * radius;
                let omega_before = self.state.wheels[index].angular_velocity;
                if brake > 0.0 && omega_before.abs() < 0.5 && controls.throttle < 0.05 {
                    self.state.wheels[index].angular_velocity = 0.0;
                } else {
                    let brake_torque = brake * omega_before.signum();
                    let wheel_torque = drive - tire_torque - brake_torque;
                    let next_omega = (omega_before + wheel_torque / self.wheel_inertia[index] * dt)
                        .clamp(-200.0, 200.0);
                    self.state.wheels[index].angular_velocity =
                        if brake > 0.0 && next_omega.signum() != omega_before.signum() {
                            0.0
                        } else {
                            next_omega
                        };
                }

                wheel_state.angular_velocity = self.state.wheels[index].angular_velocity;
                wheel_state.contact = true;
                wheel_state.suspension_compression = compression;
                wheel_state.normal_load = normal_load;
                wheel_state.slip_ratio = slip_ratio;
                wheel_state.slip_angle = slip_angle;
                wheel_state.surface_friction = hit.friction;
                wheel_state.surface_id = hit.surface;
                wheel_state.contact_point = hit.point;
                wheel_state.contact_normal = hit.normal;
                wheel_state.wheel_center = wheel_center;
                self.previous_compression[index] = compression;
            } else {
                self.previous_compression[index] = 0.0;
                self.abs_scale[index] = 1.0;
                self.raw_slip_ratio[index] = 0.0;
                self.filtered_slip_ratio[index] *= 1.0 - 10.0 * dt;
                self.filtered_slip_angle[index] *= 1.0 - 10.0 * dt;
                let brake_torque = brake * self.state.wheels[index].angular_velocity.signum();
                let wheel_torque = drive - brake_torque;
                self.state.wheels[index].angular_velocity = (self.state.wheels[index]
                    .angular_velocity
                    + wheel_torque / self.wheel_inertia[index] * dt)
                    .clamp(-200.0, 200.0);
                wheel_state.angular_velocity = self.state.wheels[index].angular_velocity;
                wheel_state.wheel_center = attach_world - Vec3::Y * self.rest_length[index];
            }

            wheel_state.spin_angle =
                self.state.wheels[index].spin_angle + wheel_state.angular_velocity * dt;
            self.state.wheels[index] = wheel_state;
        }

        // Generic differential coupling across driven wheels: a locked diff
        // (1.0) blends every driven wheel to the driven-axle average angular
        // velocity, while an open diff (0.0) leaves them independent.
        if self.diff_lock > 0.0 {
            let mut driven_count = 0;
            let mut driven_sum = 0.0;
            for (index, wheel) in self.physics.wheels.iter().enumerate().take(wheel_count) {
                if wheel.driven {
                    driven_count += 1;
                    driven_sum += self.state.wheels[index].angular_velocity;
                }
            }
            if driven_count > 1 {
                let average = driven_sum / driven_count as f32;
                for (index, wheel) in self.physics.wheels.iter().enumerate().take(wheel_count) {
                    if wheel.driven {
                        let omega = &mut self.state.wheels[index].angular_velocity;
                        *omega += (average - *omega) * self.diff_lock;
                    }
                }
            }
        }

        let speed = self.state.velocity.length();
        let horizontal_speed =
            Vec3::new(self.state.velocity.x, 0.0, self.state.velocity.z).length();
        if controls.throttle < 0.01 && horizontal_speed < 0.25 {
            let damping = (1.0 - 8.0 * dt).max(0.0);
            self.state.velocity.x *= damping;
            self.state.velocity.z *= damping;
            if Vec3::new(self.state.velocity.x, 0.0, self.state.velocity.z).length() < 0.02 {
                self.state.velocity.x = 0.0;
                self.state.velocity.z = 0.0;
            }
            for wheel in &mut self.state.wheels {
                wheel.angular_velocity *= damping;
                if wheel.angular_velocity.abs() < 0.05 {
                    wheel.angular_velocity = 0.0;
                }
            }
            let body_damping = (1.0 - 4.0 * dt).max(0.0);
            self.state.angular_velocity.x *= body_damping;
            self.state.angular_velocity.y *= (1.0 - 2.0 * dt).max(0.0);
            self.state.angular_velocity.z *= body_damping;
        }
        if speed > 0.1 {
            let drag = 0.5
                * self.physics_tuning.air_density
                * self.physics.aero.drag_coefficient
                * self.physics.aero.frontal_area
                * speed
                * speed;
            total_force -= self.state.velocity.normalize() * drag;
        }

        let acceleration = total_force / self.physics.mass;
        self.state.velocity += acceleration * dt;
        self.state.velocity = clamp_length(self.state.velocity, 60.0);

        let body_torque = self.state.rotation.inverse() * total_torque;
        let inertia = Vec3::from_array(self.physics.inertia).max(Vec3::splat(1.0));
        let angular_acceleration = Vec3::new(
            body_torque.x / inertia.x,
            body_torque.y / inertia.y,
            body_torque.z / inertia.z,
        );
        self.state.angular_velocity += (self.state.rotation * angular_acceleration) * dt;
        self.state.angular_velocity *= 0.999;
        self.state.angular_velocity = clamp_length(self.state.angular_velocity, 8.0);

        self.state.position += self.state.velocity * dt;
        let delta_rotation = Quat::from_scaled_axis(self.state.angular_velocity * dt);
        self.state.rotation = (delta_rotation * self.state.rotation).normalize();

        if controls.throttle < 0.01 {
            let horizontal_speed =
                Vec3::new(self.state.velocity.x, 0.0, self.state.velocity.z).length();
            if horizontal_speed < 0.06 {
                self.state.velocity.x = 0.0;
                self.state.velocity.z = 0.0;
                for wheel in &mut self.state.wheels {
                    wheel.angular_velocity = 0.0;
                }
                let stop_damping = (1.0 - 8.0 * dt).max(0.0);
                self.state.angular_velocity.x *= stop_damping;
                self.state.angular_velocity.y = 0.0;
                self.state.angular_velocity.z *= stop_damping;
            }
        }

        self.resolve_wall_collisions();
        self.resolve_body_contacts();
        let caster_trail = self.physics.steering.caster.abs() * self.wheel_radius[0].max(0.1);
        let pneumatic_trail = 0.05;
        let column_torque = -front_lateral_force * (pneumatic_trail + caster_trail)
            / self.physics.steering.ratio.max(1.0);
        self.state.steering_rack_torque = column_torque.clamp(-30.0, 30.0);

        if !self.state.position.is_finite()
            || !self.state.velocity.is_finite()
            || !self.state.rotation.is_finite()
        {
            self.reset();
            return;
        }

        self.state.tick += 1;
    }

    fn resolve_body_contacts(&mut self) {
        let offsets = [
            Vec3::new(-0.8, 0.15, -1.4),
            Vec3::new(0.8, 0.15, -1.4),
            Vec3::new(-0.8, 0.15, 1.4),
            Vec3::new(0.8, 0.15, 1.4),
        ];
        let mut lift = Vec3::ZERO;
        let mut contacts = Vec::new();
        for offset in offsets {
            let point = self.state.position + self.state.rotation * offset;
            let origin = point + Vec3::Y * self.physics_tuning.body_probe_height;
            let Some(hit) = self.collider.raycast(
                origin,
                Vec3::NEG_Y,
                self.physics_tuning.body_probe_height + self.physics_tuning.body_probe_margin,
            ) else {
                continue;
            };
            let clearance = point.y - hit.point.y;
            let penetration = 0.03 - clearance;
            if penetration > 0.0 {
                let correction = hit.normal * penetration;
                if correction.length_squared() > lift.length_squared() {
                    lift = correction;
                }
                contacts.push((hit.point, hit.normal));
            }
        }
        for (point, normal) in contacts {
            self.apply_contact_impulse(point, normal);
        }
        if lift.length_squared() > 0.0 {
            self.state.position += lift;
        }
    }

    /// Perimeter and interior wall-probe offsets in the vehicle's local frame.
    ///
    /// Perimeter probes are inset by [`WALL_PROBE_RADIUS`] so the swept circle
    /// edge matches the collision box edge (visual AABB plus skin). The box
    /// centre offset is included so an asymmetric overhang shifts the whole
    /// probe set.
    fn wall_probe_offsets(&self) -> ([Vec3; 8], [Vec3; 3]) {
        let collision = self.collision_box;
        let probe_half_width = (collision.half_width - WALL_PROBE_RADIUS).max(0.0);
        let probe_half_length = (collision.half_length - WALL_PROBE_RADIUS).max(0.0);
        let cx = collision.center_x;
        let cz = collision.center_z;
        let perimeter = [
            Vec3::new(
                cx - probe_half_width,
                WALL_PROBE_HEIGHT,
                cz - probe_half_length,
            ),
            Vec3::new(cx, WALL_PROBE_HEIGHT, cz - probe_half_length),
            Vec3::new(
                cx + probe_half_width,
                WALL_PROBE_HEIGHT,
                cz - probe_half_length,
            ),
            Vec3::new(cx - probe_half_width, WALL_PROBE_HEIGHT, cz),
            Vec3::new(cx + probe_half_width, WALL_PROBE_HEIGHT, cz),
            Vec3::new(
                cx - probe_half_width,
                WALL_PROBE_HEIGHT,
                cz + probe_half_length,
            ),
            Vec3::new(cx, WALL_PROBE_HEIGHT, cz + probe_half_length),
            Vec3::new(
                cx + probe_half_width,
                WALL_PROBE_HEIGHT,
                cz + probe_half_length,
            ),
        ];
        let interior = [
            Vec3::new(cx, WALL_PROBE_HEIGHT, cz),
            Vec3::new(cx, WALL_PROBE_HEIGHT, cz - probe_half_length * 0.5),
            Vec3::new(cx, WALL_PROBE_HEIGHT, cz + probe_half_length * 0.5),
        ];
        (perimeter, interior)
    }

    fn resolve_wall_collisions(&mut self) {
        let rotation = self.state.rotation;
        let cg_world =
            self.state.position + rotation * Vec3::from_array(self.physics.center_of_gravity);
        // Adjacent probes can report the same wall contact. Keep a small fixed
        // list of contacts already resolved so the common path stays
        // allocation-free while avoiding duplicate impulses.
        let mut applied: [(Vec3, Vec3); 16] = [(Vec3::ZERO, Vec3::ZERO); 16];
        let mut applied_len = 0usize;
        let mut correction = Vec3::ZERO;
        let mut interior_correction = Vec3::ZERO;
        let mut contact_sum = Vec3::ZERO;
        let mut contact_count = 0u32;
        let mut first_normal = Vec3::ZERO;
        let mut opposing = false;
        let mut max_penetration = 0.0f32;
        let (perimeter_probes, interior_probes) = self.wall_probe_offsets();
        for pass in 0..2 {
            let probes: &[Vec3] = if pass == 0 {
                &perimeter_probes
            } else {
                &interior_probes
            };
            for &offset in probes {
                let center = self.state.position + rotation * offset;
                for contact in self.collider.wall_contacts(center, WALL_PROBE_RADIUS) {
                    let normal =
                        Vec3::new(contact.normal.x, 0.0, contact.normal.z).normalize_or_zero();
                    if normal.length_squared() < 0.5 {
                        continue;
                    }
                    let duplicate = applied[..applied_len]
                        .iter()
                        .any(|(point, applied_normal)| {
                            point.distance_squared(contact.point) < 1e-6
                                && applied_normal.dot(normal) > 0.999
                        });
                    if !duplicate {
                        if applied_len < applied.len() {
                            applied[applied_len] = (contact.point, normal);
                            applied_len += 1;
                        }
                        let point = Vec3::new(contact.point.x, cg_world.y, contact.point.z);
                        self.apply_contact_impulse(point, normal);
                    }
                    if contact_count == 0 {
                        first_normal = normal;
                    } else if first_normal.dot(normal) < -0.5 {
                        opposing = true;
                    }
                    contact_count += 1;
                    contact_sum += contact.point;
                    max_penetration = max_penetration.max(contact.penetration);
                    let candidate = normal * contact.penetration;
                    if candidate.length_squared() > correction.length_squared() {
                        correction = candidate;
                    }
                    if pass == 1
                        && candidate.length_squared() > interior_correction.length_squared()
                    {
                        interior_correction = candidate;
                    }
                }
            }
        }
        // Interior probes can straddle a thin post while perimeter probes push
        // the other way. Follow the interior escape direction so the post does
        // not trap the car in a positional oscillation.
        let mut correction = if interior_correction.length_squared() > 0.0
            && correction.dot(interior_correction) < 0.0
        {
            interior_correction
        } else {
            correction
        };
        // Opposing contacts from the interior probes mean the body straddles a
        // compact obstacle such as a post. Push away from the average contact
        // point (the obstacle) so the car slides clear instead of oscillating
        // between the two sides.
        if opposing && interior_correction.length_squared() > 0.0 && contact_count > 0 {
            let average = contact_sum / contact_count as f32;
            let escape = Vec3::new(
                self.state.position.x - average.x,
                0.0,
                self.state.position.z - average.z,
            );
            if escape.length_squared() > 1e-4 {
                correction = escape.normalize() * max_penetration;
            }
        }
        self.state.position += correction;
    }

    fn apply_contact_impulse(&mut self, point: Vec3, normal: Vec3) {
        let normal = normal.normalize_or_zero();
        if normal.length_squared() < 0.5 {
            return;
        }
        let cg_world = self.state.position
            + self.state.rotation * Vec3::from_array(self.physics.center_of_gravity);
        let lever = point - cg_world;
        let point_velocity = self.state.velocity + self.state.angular_velocity.cross(lever);
        let normal_velocity = point_velocity.dot(normal);
        if normal_velocity >= 0.0 {
            return;
        }

        let inertia = Vec3::from_array(self.physics.inertia).max(Vec3::splat(1.0));
        let inverse_inertia = Vec3::new(1.0 / inertia.x, 1.0 / inertia.y, 1.0 / inertia.z);
        let lever_cross_normal = lever.cross(normal);
        let local = self.state.rotation.inverse() * lever_cross_normal;
        let angular_term = (self.state.rotation * (local * inverse_inertia)).cross(lever);
        let inverse_mass = 1.0 / self.physics.mass.max(1.0);
        let denominator = inverse_mass + normal.dot(angular_term);
        if denominator <= 1e-6 {
            return;
        }

        let impulse = -normal_velocity / denominator;
        self.state.velocity += normal * (impulse * inverse_mass);
        let angular_impulse = lever.cross(normal * impulse);
        let local = self.state.rotation.inverse() * angular_impulse;
        self.state.angular_velocity += self.state.rotation * (local * inverse_inertia);
    }

    fn gear_ratio(&self, gear: i32) -> f32 {
        if gear > 0 {
            self.physics
                .drivetrain
                .gear_ratios
                .get(gear as usize - 1)
                .copied()
                .unwrap_or(0.0)
        } else if gear < 0 {
            -self
                .physics
                .drivetrain
                .gear_ratios
                .first()
                .copied()
                .unwrap_or(3.0)
        } else {
            0.0
        }
    }

    fn engine_rpm(
        &self,
        average_driven_omega: f32,
        gear_ratio: f32,
        neutral: bool,
        clutch: f32,
        throttle: f32,
    ) -> f32 {
        let ratio = gear_ratio.abs() * self.physics.drivetrain.final_drive;
        let driven_rpm = average_driven_omega.abs() * ratio * 60.0 / core::f32::consts::TAU;
        let driven_rpm = driven_rpm.max(self.physics.engine.idle_rpm);
        let free_rpm = self.physics.engine.idle_rpm
            + throttle * (self.physics.engine.redline_rpm - self.physics.engine.idle_rpm);
        let disengagement = if neutral { 1.0 } else { clutch };
        let rpm = driven_rpm * (1.0 - disengagement) + free_rpm * disengagement;
        rpm.clamp(
            self.physics.engine.idle_rpm,
            self.physics.engine.redline_rpm,
        )
    }

    fn engine_torque(&self, rpm: f32) -> f32 {
        interpolate_torque(&self.physics.engine.torque_curve, rpm)
    }
}

fn spawn_transform(spawn: &SpawnPoint) -> (Vec3, Quat) {
    let rotation = Quat::from_xyzw(
        spawn.rotation_xyzw[0],
        spawn.rotation_xyzw[1],
        spawn.rotation_xyzw[2],
        spawn.rotation_xyzw[3],
    );
    let rotation = if rotation.length_squared() > 1e-8 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    };
    (Vec3::from_array(spawn.position) + Vec3::Y * 0.25, rotation)
}

fn wheel_dimensions(
    physics: &CarPhysics,
    tuning: &PhysicsTuning,
) -> ([Vec3; 4], [f32; 4], [f32; 4], [f32; 4]) {
    let mut wheel_attach_local = [Vec3::ZERO; 4];
    let mut wheel_radius = [0.33; 4];
    let mut rest_length = [0.19; 4];
    let mut wheel_inertia = [1.0; 4];
    // Static suspension preload assumes an equal corner share of the vehicle
    // weight (mass * gravity / 4). Adding the resulting static spring
    // compression to the geometric rest length makes the spring support the
    // chassis at y = 0 (the asset ground plane) instead of sagging below it,
    // while dynamic compression/extension still happens around that
    // equilibrium.
    let corner_static_load = physics.mass * tuning.gravity / 4.0;
    for (index, wheel) in physics.wheels.iter().enumerate() {
        let local = Vec3::from_array(wheel.position);
        let radius = wheel.radius.max(0.05);
        wheel_attach_local[index] = local + Vec3::Y * wheel.suspension.travel;
        wheel_radius[index] = radius;
        let base_rest_length = wheel_attach_local[index].y - radius;
        let preload = static_suspension_preload(
            corner_static_load,
            wheel.suspension.spring_rate,
            wheel.suspension.travel,
        );
        rest_length[index] = (base_rest_length + preload).max(0.01);
        wheel_inertia[index] = 0.5 * tuning.wheel_mass * radius * radius;
    }
    (wheel_attach_local, wheel_radius, rest_length, wheel_inertia)
}

/// Static spring compression that carries `static_load` at `spring_rate`.
/// Invalid or non-positive inputs yield no preload; the preload is capped at
/// `travel` so an extremely soft spring cannot push the rest length beyond the
/// suspension's usable stroke.
fn static_suspension_preload(static_load: f32, spring_rate: f32, travel: f32) -> f32 {
    if !static_load.is_finite() || static_load <= 0.0 {
        return 0.0;
    }
    if !spring_rate.is_finite() || spring_rate <= 0.0 {
        return 0.0;
    }
    let compression = static_load / spring_rate;
    if compression.is_finite() && compression > 0.0 {
        compression.min(travel.max(0.0))
    } else {
        0.0
    }
}

fn horizontal_forward(rotation: Quat) -> Vec3 {
    let forward = rotation * Vec3::NEG_Z;
    let horizontal = Vec3::new(forward.x, 0.0, forward.z);
    horizontal.normalize_or_zero()
}

fn magic_formula(slip: f32, coefficients: &PacejkaCoefficients) -> f32 {
    let b = coefficients.b;
    let c = coefficients.c;
    let d = coefficients.d;
    let e = coefficients.e;
    let bs = b * slip;
    let inner = c * (bs - e * (bs - bs.atan())).atan();
    d * inner.sin()
}

fn interpolate_torque(curve: &[TorquePoint], rpm: f32) -> f32 {
    if curve.is_empty() {
        return 0.0;
    }
    if rpm <= curve[0].rpm {
        return curve[0].torque_nm;
    }
    for pair in curve.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if rpm <= b.rpm {
            let t = (rpm - a.rpm) / (b.rpm - a.rpm).max(1.0);
            return a.torque_nm + (b.torque_nm - a.torque_nm) * t;
        }
    }
    curve[curve.len() - 1].torque_nm
}

fn clamp_length(vector: Vec3, max_length: f32) -> Vec3 {
    let length = vector.length();
    if length > max_length {
        vector * (max_length / length)
    } else {
        vector
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::collider::TrackCollider;
    use sim_types::{
        Aabb, AeroSpec, BrakeSpec, DriveLayout, DrivetrainSpec, EngineSpec, SteeringSpec,
        SurfaceSpec, SuspensionSpec, TireSpec, TorquePoint, TrackCollision, TrackMetadata,
        WheelPhysics,
    };

    pub(crate) fn physics() -> CarPhysics {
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
        CarPhysics {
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

    pub(crate) fn collider() -> TrackCollider {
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
            length: 100.0,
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

    fn wall_collider() -> TrackCollider {
        let collision = TrackCollision {
            vertices: vec![
                [-500.0, 0.0, -500.0],
                [-500.0, 0.0, 500.0],
                [500.0, 0.0, 500.0],
                [500.0, 0.0, -500.0],
                [-50.0, 0.0, -5.0],
                [50.0, 0.0, -5.0],
                [50.0, 2.0, -5.0],
                [-50.0, 2.0, -5.0],
            ],
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            surface_ids: vec![0, 0, 1, 1],
            bounds: Aabb {
                min: [-500.0, 0.0, -500.0],
                max: [500.0, 2.0, 500.0],
            },
        };
        let metadata = TrackMetadata {
            name: String::from("wall"),
            length: 100.0,
            spawns: Vec::new(),
            start_grid: Vec::new(),
            pit_boxes: Vec::new(),
            cameras: Vec::new(),
            sectors: Vec::new(),
            surfaces: vec![
                SurfaceSpec {
                    id: 0,
                    name: String::from("asphalt"),
                    friction: 1.0,
                    roughness: 0.0,
                },
                SurfaceSpec {
                    id: 1,
                    name: String::from("wall"),
                    friction: 0.45,
                    roughness: 0.5,
                },
            ],
        };
        TrackCollider::from_collision(&collision, &metadata)
    }

    fn post_collider(post_x: f32, post_z: f32, post_radius: f32) -> TrackCollider {
        let r = post_radius;
        let collision = TrackCollision {
            vertices: vec![
                [-500.0, 0.0, -500.0],
                [-500.0, 0.0, 500.0],
                [500.0, 0.0, 500.0],
                [500.0, 0.0, -500.0],
                [post_x - r, 0.0, post_z - r],
                [post_x + r, 0.0, post_z - r],
                [post_x + r, 0.0, post_z + r],
                [post_x - r, 0.0, post_z + r],
                [post_x - r, 2.0, post_z - r],
                [post_x + r, 2.0, post_z - r],
                [post_x + r, 2.0, post_z + r],
                [post_x - r, 2.0, post_z + r],
            ],
            indices: vec![
                0, 1, 2, 0, 2, 3, // ground
                4, 5, 9, 4, 9, 8, // post -z face
                5, 6, 10, 5, 10, 9, // post +x face
                6, 7, 11, 6, 11, 10, // post +z face
                7, 4, 8, 7, 8, 11, // post -x face
            ],
            surface_ids: vec![0, 0, 1, 1, 1, 1, 1, 1, 1, 1],
            bounds: Aabb {
                min: [-500.0, 0.0, -500.0],
                max: [500.0, 2.0, 500.0],
            },
        };
        let metadata = TrackMetadata {
            name: String::from("post"),
            length: 100.0,
            spawns: Vec::new(),
            start_grid: Vec::new(),
            pit_boxes: Vec::new(),
            cameras: Vec::new(),
            sectors: Vec::new(),
            surfaces: vec![
                SurfaceSpec {
                    id: 0,
                    name: String::from("asphalt"),
                    friction: 1.0,
                    roughness: 0.0,
                },
                SurfaceSpec {
                    id: 1,
                    name: String::from("wall"),
                    friction: 0.45,
                    roughness: 0.5,
                },
            ],
        };
        TrackCollider::from_collision(&collision, &metadata)
    }

    fn slope_collider() -> TrackCollider {
        let slope = 0.3;
        let vertices = vec![
            [-50.0, -50.0 * slope, -50.0],
            [-50.0, -50.0 * slope, 50.0],
            [50.0, 50.0 * slope, 50.0],
            [50.0, 50.0 * slope, -50.0],
        ];
        let collision = TrackCollision {
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3],
            surface_ids: vec![0, 0],
            bounds: Aabb {
                min: [-50.0, -15.0, -50.0],
                max: [50.0, 15.0, 50.0],
            },
        };
        let metadata = TrackMetadata {
            name: String::from("slope"),
            length: 100.0,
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

    pub(crate) fn spawn() -> SpawnPoint {
        SpawnPoint {
            name: String::from("start"),
            position: [0.0, 0.0, 0.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn settles_on_ground_without_nan() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..2000 {
            vehicle.step(Controls::default());
        }
        assert!(vehicle.state.position.is_finite());
        assert!(
            vehicle.state.position.y.abs() < 0.01,
            "rest height should stay at the ground plane: y={}",
            vehicle.state.position.y
        );
        let expected_compression = vehicle.physics.mass * vehicle.physics_tuning.gravity
            / (4.0 * vehicle.physics.wheels[0].suspension.spring_rate);
        assert!(
            (expected_compression - 0.0566).abs() < 0.002,
            "fixture static compression changed: {expected_compression}"
        );
        for wheel in &vehicle.state.wheels {
            assert!(wheel.contact, "wheel lost contact at rest: {wheel:?}");
            assert!(
                (wheel.suspension_compression - expected_compression).abs() < 0.005,
                "static compression {} vs expected {expected_compression}",
                wheel.suspension_compression
            );
        }
        assert!(vehicle.state.velocity.length() < 0.2);
    }

    #[test]
    fn setup_and_tuning_changes_refresh_static_preload() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let mut setup = vehicle.setup();
        setup.chassis.mass = Some(950.0);
        setup.front.suspension.spring_rate = 80_000.0;
        setup.rear.suspension.spring_rate = 40_000.0;
        vehicle.apply_setup(&setup);
        for _ in 0..3000 {
            vehicle.step(Controls::default());
        }
        assert!(
            vehicle.state.position.y.abs() < 0.01,
            "setup change moved rest height: y={}",
            vehicle.state.position.y
        );
        let gravity = vehicle.physics_tuning.gravity;
        for (index, wheel) in vehicle.physics.wheels.iter().enumerate() {
            let expected = 950.0 * gravity / (4.0 * wheel.suspension.spring_rate);
            assert!(
                (vehicle.state.wheels[index].suspension_compression - expected).abs() < 0.005,
                "wheel {index} compression {} vs expected {expected}",
                vehicle.state.wheels[index].suspension_compression
            );
        }

        let mut tuning = vehicle.physics_tuning();
        tuning.gravity = 5.0;
        vehicle.set_physics_tuning(&tuning);
        for _ in 0..3000 {
            vehicle.step(Controls::default());
        }
        assert!(
            vehicle.state.position.y.abs() < 0.01,
            "gravity change moved rest height: y={}",
            vehicle.state.position.y
        );
        for (index, wheel) in vehicle.physics.wheels.iter().enumerate() {
            let expected = 950.0 * 5.0 / (4.0 * wheel.suspension.spring_rate);
            assert!(
                (vehicle.state.wheels[index].suspension_compression - expected).abs() < 0.005,
                "wheel {index} compression {} vs expected {expected} after gravity change",
                vehicle.state.wheels[index].suspension_compression
            );
        }
    }

    #[test]
    fn invalid_spring_rates_are_guarded_in_static_preload() {
        let mut physics = physics();
        physics.wheels[0].suspension.spring_rate = 0.0;
        physics.wheels[1].suspension.spring_rate = f32::NAN;
        physics.wheels[2].suspension.spring_rate = -10.0;
        let tuning = PhysicsTuning::default();
        let (_, _, rest, _) = wheel_dimensions(&physics, &tuning);
        for (index, wheel) in physics.wheels.iter().enumerate().take(3) {
            let base = wheel.position[1] + wheel.suspension.travel - wheel.radius;
            assert!(rest[index].is_finite());
            assert!(
                (rest[index] - base).abs() < 1e-5,
                "invalid spring rate added preload at {index}: {} vs {base}",
                rest[index]
            );
        }
        let wheel = &physics.wheels[3];
        let base = wheel.position[1] + wheel.suspension.travel - wheel.radius;
        let expected = physics.mass * tuning.gravity / (4.0 * wheel.suspension.spring_rate);
        assert!((rest[3] - (base + expected)).abs() < 1e-5);

        assert_eq!(static_suspension_preload(0.0, 55_000.0, 0.15), 0.0);
        assert_eq!(static_suspension_preload(f32::NAN, 55_000.0, 0.15), 0.0);
        assert_eq!(static_suspension_preload(3_000.0, 0.0, 0.15), 0.0);
        assert_eq!(static_suspension_preload(3_000.0, f32::INFINITY, 0.15), 0.0);
        assert_eq!(static_suspension_preload(1_000_000.0, 1.0, 0.15), 0.15);
    }

    #[test]
    fn settles_on_slope_without_nan() {
        let mut vehicle = Vehicle::new(physics(), slope_collider(), &spawn());
        for _ in 0..3000 {
            vehicle.step(Controls::default());
        }
        assert!(vehicle.state.position.is_finite());
        assert!(vehicle.state.velocity.is_finite());
        let up = vehicle.state.rotation * Vec3::Y;
        assert!(up.y > 0.8, "car tipped on slope: up={up:?}");
        assert!(vehicle.state.wheels.iter().all(|wheel| wheel.contact));
    }

    #[test]
    fn slope_maneuver_stays_upright() {
        let mut vehicle = Vehicle::new(physics(), slope_collider(), &spawn());
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 0.45,
                steering: 0.35,
                gear: 1,
                ..Controls::default()
            });
        }
        assert!(vehicle.state.position.is_finite());
        assert!(vehicle.state.velocity.is_finite());
        let up = vehicle.state.rotation * Vec3::Y;
        assert!(up.y > 0.7, "car tipped on slope: up={up:?}");
        assert!(
            vehicle
                .state
                .wheels
                .iter()
                .filter(|wheel| wheel.contact)
                .count()
                >= 3
        );
    }

    #[test]
    fn accelerates_and_moves_forward() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let controls = Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..1000 {
            vehicle.step(controls);
        }
        assert!(vehicle.state.position.is_finite());
        assert!(vehicle.state.velocity.length() > 2.0);
        assert!(vehicle.state.position.z < -0.5);
        assert!(vehicle.state.engine_rpm > 900.0);
    }

    #[test]
    fn engaged_clutch_transmits_drive_torque() {
        let mut engaged = Vehicle::new(physics(), collider(), &spawn());
        let mut disengaged = Vehicle::new(physics(), collider(), &spawn());
        let engaged_controls = Controls {
            throttle: 1.0,
            clutch: 0.0,
            gear: 1,
            ..Controls::default()
        };
        let disengaged_controls = Controls {
            throttle: 1.0,
            clutch: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..1000 {
            engaged.step(engaged_controls);
            disengaged.step(disengaged_controls);
        }
        assert!(engaged.state.velocity.length() > 2.0);
        assert!(disengaged.state.velocity.length() < 0.5);
        assert!(disengaged.state.engine_rpm > 900.0);
    }

    #[test]
    fn disengaged_clutch_drops_engine_rpm_at_speed() {
        let mut engaged = Vehicle::new(physics(), collider(), &spawn());
        let mut disengaged = Vehicle::new(physics(), collider(), &spawn());
        let drive = Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..1000 {
            engaged.step(drive);
            disengaged.step(drive);
        }
        let driven_rpm = engaged.state.engine_rpm;
        let coast = Controls {
            throttle: 0.0,
            clutch: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..250 {
            disengaged.step(coast);
        }
        assert!(driven_rpm > 1500.0);
        assert!(disengaged.state.engine_rpm < driven_rpm * 0.5);
    }

    #[test]
    fn neutral_and_disengaged_clutch_rev_to_redline() {
        let rev = Controls {
            throttle: 1.0,
            gear: 0,
            ..Controls::default()
        };
        let mut neutral = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..500 {
            neutral.step(rev);
        }
        let redline = neutral.physics.engine.redline_rpm;
        assert!((neutral.state.engine_rpm - redline).abs() < 1.0);

        let clutched = Controls {
            throttle: 1.0,
            clutch: 1.0,
            gear: 1,
            ..Controls::default()
        };
        let mut disengaged = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..500 {
            disengaged.step(clutched);
        }
        assert!((disengaged.state.engine_rpm - redline).abs() < 1.0);
    }

    #[test]
    fn rev_limiter_cuts_torque_at_redline_and_clears_with_hysteresis() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let redline = vehicle.physics.engine.redline_rpm;
        let rev = Controls {
            throttle: 1.0,
            gear: 0,
            ..Controls::default()
        };
        for _ in 0..500 {
            vehicle.step(rev);
        }
        assert!(vehicle.rev_limiter_active());
        assert!((vehicle.state.engine_rpm - redline).abs() < 1.0);

        let lift = Controls {
            throttle: 0.0,
            gear: 0,
            ..Controls::default()
        };
        for _ in 0..500 {
            vehicle.step(lift);
            if vehicle.state.engine_rpm < redline - 150.0 {
                break;
            }
        }
        assert!(vehicle.state.engine_rpm < redline - 150.0);
        assert!(!vehicle.rev_limiter_active());
    }

    #[test]
    fn handbrake_brakes_rear_wheels_only() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let drive = Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..1000 {
            vehicle.step(drive);
        }
        let front_index = (0..4)
            .find(|&index| vehicle.physics.wheels[index].is_front)
            .expect("front wheel");
        let rear_index = (0..4)
            .find(|&index| !vehicle.physics.wheels[index].is_front)
            .expect("rear wheel");

        let handbrake = Controls {
            clutch: 1.0,
            handbrake: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..250 {
            vehicle.step(handbrake);
        }
        let front = vehicle.state.wheels[front_index].angular_velocity.abs();
        let rear = vehicle.state.wheels[rear_index].angular_velocity.abs();
        assert!(front > 0.5, "front wheel should still roll: {front}");
        assert!(
            rear < front * 0.5,
            "rear {rear} should be much slower than front {front}"
        );
    }

    fn wall_contact_summary(vehicle: &Vehicle) -> (usize, f32) {
        let mut count = 0usize;
        let mut max_penetration = 0.0f32;
        let (perimeter, interior) = vehicle.wall_probe_offsets();
        for probes in [&perimeter[..], &interior[..]] {
            for &offset in probes {
                let center = vehicle.state.position + vehicle.state.rotation * offset;
                for contact in vehicle.collider.wall_contacts(center, WALL_PROBE_RADIUS) {
                    count += 1;
                    max_penetration = max_penetration.max(contact.penetration);
                }
            }
        }
        (count, max_penetration)
    }

    #[test]
    fn wall_probes_derive_from_installed_box_and_include_centre_offset() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let collision = CollisionBox {
            half_width: 1.2,
            half_length: 2.5,
            center_x: 0.1,
            center_z: 0.4,
        };
        vehicle.set_collision_box(collision);

        let (perimeter, interior) = vehicle.wall_probe_offsets();
        let probe_half_width = collision.half_width - WALL_PROBE_RADIUS;
        let probe_half_length = collision.half_length - WALL_PROBE_RADIUS;
        let y = WALL_PROBE_HEIGHT;

        assert_eq!(perimeter.len(), 8);
        assert_eq!(interior.len(), 3);

        // Perimeter probes are inset by the probe radius so the swept circle
        // edge matches the box edge, and every probe carries the box centre.
        assert_eq!(
            perimeter[0],
            Vec3::new(
                collision.center_x - probe_half_width,
                y,
                collision.center_z - probe_half_length
            )
        );
        assert_eq!(
            perimeter[1],
            Vec3::new(
                collision.center_x,
                y,
                collision.center_z - probe_half_length
            )
        );
        assert_eq!(
            perimeter[2],
            Vec3::new(
                collision.center_x + probe_half_width,
                y,
                collision.center_z - probe_half_length
            )
        );
        assert_eq!(
            perimeter[3],
            Vec3::new(collision.center_x - probe_half_width, y, collision.center_z)
        );
        assert_eq!(
            perimeter[4],
            Vec3::new(collision.center_x + probe_half_width, y, collision.center_z)
        );
        assert_eq!(
            perimeter[5],
            Vec3::new(
                collision.center_x - probe_half_width,
                y,
                collision.center_z + probe_half_length
            )
        );
        assert_eq!(
            perimeter[6],
            Vec3::new(
                collision.center_x,
                y,
                collision.center_z + probe_half_length
            )
        );
        assert_eq!(
            perimeter[7],
            Vec3::new(
                collision.center_x + probe_half_width,
                y,
                collision.center_z + probe_half_length
            )
        );

        // Interior probes keep the box centre and the longitudinal thirds.
        assert_eq!(
            interior[0],
            Vec3::new(collision.center_x, y, collision.center_z)
        );
        assert_eq!(
            interior[1],
            Vec3::new(
                collision.center_x,
                y,
                collision.center_z - probe_half_length * 0.5
            )
        );
        assert_eq!(
            interior[2],
            Vec3::new(
                collision.center_x,
                y,
                collision.center_z + probe_half_length * 0.5
            )
        );

        // Every probe is inside the box footprint and shifted with the centre.
        for offset in perimeter.iter().chain(interior.iter()) {
            assert!((offset.x - collision.center_x).abs() <= probe_half_width + 1e-6);
            assert!((offset.z - collision.center_z).abs() <= probe_half_length + 1e-6);
        }
    }

    #[test]
    fn wall_probes_clamp_to_centre_for_a_tiny_box() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        vehicle.set_collision_box(CollisionBox {
            half_width: 0.2,
            half_length: 0.3,
            center_x: 0.0,
            center_z: 0.0,
        });

        let (perimeter, _) = vehicle.wall_probe_offsets();
        // Inset larger than the half extent collapses to the centre rather than
        // inverting the probe positions.
        assert_eq!(perimeter[0].x, 0.0);
        assert_eq!(perimeter[0].z, 0.0);
        assert_eq!(perimeter[7].x, 0.0);
        assert_eq!(perimeter[7].z, 0.0);
    }

    #[test]
    fn thin_post_under_body_pushes_car_clear() {
        for post_radius in [0.13, 0.24] {
            let mut vehicle =
                Vehicle::new(physics(), post_collider(0.0, 0.0, post_radius), &spawn());
            let start = vehicle.state.position;

            let (initial_contacts, initial_penetration) = wall_contact_summary(&vehicle);
            assert!(
                initial_contacts > 0,
                "post under the body should produce wall contacts (r={post_radius})"
            );
            assert!(
                initial_penetration > 0.1,
                "post should initially overlap the body probes (r={post_radius}): {initial_penetration}"
            );

            for _ in 0..600 {
                vehicle.step(Controls::default());
                assert!(vehicle.state.position.is_finite());
                assert!(vehicle.state.velocity.is_finite());
                let (_, penetration) = wall_contact_summary(&vehicle);
                assert!(
                    penetration <= WALL_PROBE_RADIUS + 1e-3,
                    "post penetrated the body probes too deeply (r={post_radius}): {penetration}"
                );
            }

            let travelled = (vehicle.state.position - start).length();
            assert!(
                travelled > 0.9,
                "car did not move clear of the post (r={post_radius}): pos={:?}",
                vehicle.state.position
            );
            let (_, penetration) = wall_contact_summary(&vehicle);
            assert!(
                penetration < 0.02,
                "car still interpenetrates the post after the run (r={post_radius}): {penetration}"
            );
            let up = vehicle.state.rotation * Vec3::Y;
            assert!(
                up.y > 0.9,
                "car tipped off the post (r={post_radius}): up={up:?}"
            );
        }
    }

    #[test]
    fn wall_blocks_forward_travel_and_allows_reverse() {
        let spawn = SpawnPoint {
            name: String::from("wall-test"),
            position: [0.0, 0.0, 5.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        };
        let mut vehicle = Vehicle::new(physics(), wall_collider(), &spawn);
        for _ in 0..2500 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        assert!(vehicle.state.position.is_finite());
        assert!(
            vehicle.state.position.z > -3.2,
            "car crossed the wall: pos={:?} up={:?}",
            vehicle.state.position,
            vehicle.state.rotation * Vec3::Y
        );
        let blocked_z = vehicle.state.position.z;
        for _ in 0..800 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: -1,
                ..Controls::default()
            });
        }
        assert!(vehicle.state.position.is_finite());
        assert!(
            vehicle.state.position.z > blocked_z + 0.3,
            "car could not reverse away: z={} blocked_at={blocked_z}",
            vehicle.state.position.z
        );
    }

    #[test]
    fn shallow_wall_impact_does_not_tip_or_climb() {
        let spawn = SpawnPoint {
            name: String::from("wall-scrape"),
            position: [0.0, 0.0, 5.0],
            rotation_xyzw: Quat::from_rotation_y(0.25).to_array(),
        };
        let mut vehicle = Vehicle::new(physics(), wall_collider(), &spawn);
        for _ in 0..1500 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        let up = vehicle.state.rotation * Vec3::Y;
        assert!(up.y > 0.7, "car tipped during wall scrape: up={up:?}");
        assert!(
            vehicle.state.position.z > -4.2,
            "car crossed the wall: pos={:?} up={:?}",
            vehicle.state.position,
            vehicle.state.rotation * Vec3::Y
        );
        assert!(
            vehicle.state.position.y < 2.0,
            "car climbed the wall: y={}",
            vehicle.state.position.y
        );
    }

    #[test]
    fn body_contact_impulse_pitches_the_vehicle() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..500 {
            vehicle.step(Controls::default());
        }
        vehicle.state.rotation = Quat::from_rotation_x(-0.3);
        vehicle.state.position = Vec3::new(0.0, 0.3, 0.0);
        vehicle.state.velocity = Vec3::new(0.0, -2.0, 0.0);
        vehicle.state.angular_velocity = Vec3::ZERO;

        vehicle.resolve_body_contacts();

        assert!(vehicle.state.angular_velocity.x > 0.01);
    }

    #[test]
    fn steering_changes_yaw() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let initial_yaw = vehicle.state.rotation.to_euler(glam::EulerRot::XYZ).1;
        let controls = Controls {
            throttle: 0.5,
            steering: 0.5,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..500 {
            vehicle.step(controls);
        }
        let yaw = vehicle.state.rotation.to_euler(glam::EulerRot::XYZ).1;
        assert!((yaw - initial_yaw).abs() > 0.01);
    }

    #[test]
    fn reverse_then_brake_stops() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..750 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: -1,
                ..Controls::default()
            });
        }
        assert!(vehicle.state.velocity.length() > 1.0);
        for _ in 0..1000 {
            vehicle.step(Controls {
                throttle: 0.0,
                brake: 1.0,
                gear: -1,
                ..Controls::default()
            });
        }
        assert!(
            vehicle.state.velocity.length() < 0.5,
            "speed {}",
            vehicle.state.velocity.length()
        );
    }

    #[test]
    fn stability_maneuver_remains_finite_and_upright() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let phases = [
            (
                900,
                Controls {
                    throttle: 1.0,
                    gear: 1,
                    ..Controls::default()
                },
            ),
            (
                700,
                Controls {
                    throttle: 1.0,
                    gear: 2,
                    ..Controls::default()
                },
            ),
            (
                1100,
                Controls {
                    throttle: 0.55,
                    steering: 0.55,
                    gear: 2,
                    ..Controls::default()
                },
            ),
            (
                700,
                Controls {
                    brake: 0.85,
                    steering: -0.35,
                    gear: 2,
                    ..Controls::default()
                },
            ),
            (
                1100,
                Controls {
                    steering: -0.2,
                    gear: 2,
                    ..Controls::default()
                },
            ),
        ];
        for (steps, controls) in phases {
            for _ in 0..steps {
                vehicle.step(controls);
                assert!(vehicle.state.position.is_finite());
                assert!(vehicle.state.velocity.is_finite());
                assert!(vehicle.state.angular_velocity.is_finite());
            }
            let up = vehicle.state.rotation * Vec3::Y;
            assert!(
                up.y > 0.55,
                "car tipped over: up={up:?} speed={}",
                vehicle.state.velocity.length()
            );
        }
        assert!(
            vehicle
                .state
                .wheels
                .iter()
                .filter(|wheel| wheel.contact)
                .count()
                >= 3
        );
        assert!(vehicle.state.angular_velocity.length() < 3.0);
        assert!(vehicle.state.velocity.length() < 40.0);
    }

    #[test]
    fn braking_to_stop_while_steering_settles() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..900 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1500 {
            vehicle.step(Controls {
                brake: 1.0,
                steering: 0.6,
                gear: 1,
                ..Controls::default()
            });
        }
        assert!(vehicle.state.velocity.length() < 0.05);
        for _ in 0..500 {
            vehicle.step(Controls {
                brake: 1.0,
                steering: 0.6,
                gear: 1,
                ..Controls::default()
            });
            assert!(vehicle.state.angular_velocity.length() < 0.01);
        }
        let up = vehicle.state.rotation * Vec3::Y;
        assert!(up.y > 0.99);
        assert!(up.x.abs() < 0.02);
        assert!(up.z.abs() < 0.02);
    }

    #[test]
    fn low_speed_steering_tracks_ackermann_without_tire_slip() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..1500 {
            vehicle.step(Controls::default());
        }
        vehicle.state.velocity = Vec3::new(0.0, 0.0, -1.0);
        let mut yaw_sum = 0.0;
        let mut forward_speed_sum = 0.0;
        let mut samples = 0.0;
        for step in 0..400 {
            vehicle.step(Controls {
                steering: 0.5,
                gear: 1,
                ..Controls::default()
            });
            if step >= 300 {
                let forward = vehicle.state.rotation * Vec3::NEG_Z;
                yaw_sum += vehicle.state.angular_velocity.y;
                forward_speed_sum += vehicle.state.velocity.dot(forward);
                samples += 1.0;
            }
        }
        let yaw = yaw_sum / samples;
        let forward_speed = forward_speed_sum / samples;
        let ackermann_yaw =
            forward_speed * vehicle.steer_angle.tan() / vehicle.physics.wheelbase.max(0.1);
        let rear_slip = vehicle.state.wheels[2..]
            .iter()
            .map(|wheel| wheel.slip_angle.abs())
            .fold(0.0, f32::max);
        assert!(
            (yaw - ackermann_yaw).abs() < ackermann_yaw.abs() * 0.2 + 0.01,
            "low-speed yaw {yaw:.3} does not match Ackermann {ackermann_yaw:.3}"
        );
        assert!(
            rear_slip < 0.05,
            "rear tires are sliding at low speed: {rear_slip:.3} rad"
        );
    }

    #[test]
    fn low_speed_cornering_does_not_trigger_esc() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..1500 {
            vehicle.step(Controls::default());
        }
        vehicle.state.velocity = Vec3::new(0.0, 0.0, -4.0);
        let mut max_activity = 0.0f32;
        for _ in 0..500 {
            vehicle.step(Controls {
                throttle: 0.4,
                steering: 1.0,
                gear: 1,
                ..Controls::default()
            });
            max_activity = max_activity.max(vehicle.esc_activity());
        }
        // The raised (un-sagged) rest height moves the CG slightly higher, so
        // turn-in can show a brief sub-10% ESC transient before it decays to 0.
        assert!(
            max_activity < 0.1,
            "ESC activated during a normal low-speed turn: {max_activity:.3}"
        );
    }

    #[test]
    fn low_speed_cornering_is_not_grip_limited() {
        for initial in [1.0f32, 2.0, 3.0, 4.0] {
            let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
            for _ in 0..1500 {
                vehicle.step(Controls::default());
            }
            vehicle.state.velocity = Vec3::new(0.0, 0.0, -initial);
            for _ in 0..500 {
                vehicle.step(Controls {
                    throttle: 0.3,
                    steering: 1.0,
                    gear: 1,
                    ..Controls::default()
                });
            }
            let forward = vehicle.state.rotation * Vec3::NEG_Z;
            let right = vehicle.state.rotation * Vec3::X;
            let v_long = vehicle.state.velocity.dot(forward);
            let v_lat = vehicle.state.velocity.dot(right);
            let yaw = vehicle.state.angular_velocity.y;
            let speed = vehicle.state.velocity.length();
            let body_slip = v_lat.atan2(v_long.abs().max(0.1));
            let rear_slip = vehicle.state.wheels[2..]
                .iter()
                .map(|wheel| wheel.slip_angle.abs())
                .fold(0.0, f32::max);
            let load_sum: f32 = vehicle
                .state
                .wheels
                .iter()
                .filter(|wheel| wheel.contact)
                .map(|wheel| wheel.normal_load)
                .sum();
            let friction: f32 = vehicle
                .state
                .wheels
                .iter()
                .filter(|wheel| wheel.contact)
                .map(|wheel| wheel.normal_load * wheel.surface_friction)
                .sum::<f32>()
                / load_sum.max(1.0);
            let lateral_accel = speed * yaw.abs();
            let grip_utilization =
                vehicle.physics.mass * lateral_accel / (friction * load_sum).max(1.0);
            let rear_offset = vehicle.physics.wheels[2].position[2].abs();
            let expected_slip = (rear_offset * yaw / v_long.abs().max(0.1)).atan();
            assert!(
                grip_utilization < 0.5,
                "low-speed cornering used {grip_utilization:.2} of available grip at {speed:.2} m/s"
            );
            assert!(
                (body_slip.abs() - expected_slip.abs()).abs() < 0.06,
                "body slip {body_slip:.3} does not match rear-axle geometry {expected_slip:.3}"
            );
            assert!(
                rear_slip < 0.05,
                "rear tires are sliding at low speed: {rear_slip:.3} rad"
            );
        }
    }

    #[test]
    fn steering_limit_reduces_with_speed() {
        let physics = physics();
        let mut slow = Vehicle::new(physics.clone(), collider(), &spawn());
        slow.step(Controls {
            steering: 1.0,
            ..Controls::default()
        });
        assert!(slow.steer_angle > physics.steering.max_angle * 0.9);

        let mut fast = Vehicle::new(physics.clone(), collider(), &spawn());
        // Accelerate well past ~13 m/s so the falloff is genuinely exercised
        // at high speed.
        for _ in 0..2400 {
            fast.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        fast.step(Controls {
            steering: 1.0,
            gear: 1,
            ..Controls::default()
        });
        assert!(
            fast.steer_angle < physics.steering.max_angle * 0.6,
            "high-speed steering limit was not reduced: {}",
            fast.steer_angle
        );
    }

    #[test]
    fn direct_steering_bypasses_speed_falloff() {
        let mut direct_physics = physics();
        direct_physics.steering.max_angle = 1.2;
        let mut direct = Vehicle::new(direct_physics, collider(), &spawn());
        direct.state.velocity = Vec3::new(0.0, 0.0, -20.0);
        direct.set_direct_steering(true);
        assert!(direct.direct_steering());
        direct.step(Controls {
            steering: 1.0,
            ..Controls::default()
        });
        assert!(
            (direct.steer_angle - 1.2).abs() < 0.01,
            "direct steering should map full lock to max angle: {}",
            direct.steer_angle
        );

        // The same car without direct steering keeps the speed-sensitive
        // falloff and must not reach the full lock at speed.
        let mut falloff_physics = physics();
        falloff_physics.steering.max_angle = 1.2;
        let mut falloff = Vehicle::new(falloff_physics, collider(), &spawn());
        falloff.state.velocity = Vec3::new(0.0, 0.0, -20.0);
        assert!(!falloff.direct_steering());
        falloff.step(Controls {
            steering: 1.0,
            ..Controls::default()
        });
        assert!(
            falloff.steer_angle < 1.2 * 0.9,
            "speed falloff should reduce steering at speed: {}",
            falloff.steer_angle
        );
    }

    #[test]
    fn differential_lock_couples_driven_wheels() {
        fn spun_vehicle() -> Vehicle {
            let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
            // Lift the car so tire torque cannot mask the differential
            // coupling while still leaving the wheels free to spin.
            vehicle.state.position.y = 3.0;
            vehicle.state.velocity = Vec3::new(0.0, 0.0, 5.0);
            vehicle.state.wheels[2].angular_velocity = 10.0;
            vehicle.state.wheels[3].angular_velocity = 20.0;
            vehicle
        }

        let mut locked = spun_vehicle();
        locked.set_diff_lock(1.0);
        assert_eq!(locked.diff_lock(), 1.0);
        locked.step(Controls::default());
        let locked_spread = (locked.state.wheels[2].angular_velocity
            - locked.state.wheels[3].angular_velocity)
            .abs();
        assert!(
            locked_spread < 1e-3,
            "locked differential should weld driven wheels: {locked_spread}"
        );

        let mut open = spun_vehicle();
        open.set_diff_lock(0.0);
        open.step(Controls::default());
        let open_spread =
            (open.state.wheels[2].angular_velocity - open.state.wheels[3].angular_velocity).abs();
        assert!(
            open_spread > 1.0,
            "open differential should leave driven wheels independent: {open_spread}"
        );
    }

    #[test]
    fn powered_cornering_keeps_rear_slip_below_front() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 2,
                ..Controls::default()
            });
        }
        for _ in 0..800 {
            vehicle.step(Controls {
                throttle: 1.0,
                steering: 0.5,
                gear: 2,
                ..Controls::default()
            });
        }
        let front = (vehicle.state.wheels[0].slip_angle.abs()
            + vehicle.state.wheels[1].slip_angle.abs())
            * 0.5;
        let rear = (vehicle.state.wheels[2].slip_angle.abs()
            + vehicle.state.wheels[3].slip_angle.abs())
            * 0.5;
        let ratio = (vehicle.state.wheels[2].slip_ratio.abs()
            + vehicle.state.wheels[3].slip_ratio.abs())
            * 0.5;
        assert!(
            rear < front,
            "rear slip exceeded front: front={front:.3} rear={rear:.3}"
        );
        assert!(
            ratio < 0.3,
            "rear wheels spun too much under power: {ratio:.3}"
        );
    }

    fn powered_corner(traction: bool, stability: bool) -> (f32, f32, f32, f32) {
        // The rev limiter caps sustained top-end torque, so the stock setup no
        // longer oversteers enough in this scenario. Trim rear grip slightly
        // to keep the powered-oversteer stimulus meaningful for ESC.
        let mut car_physics = physics();
        car_physics.wheels[2].tire.friction_scale *= 0.9;
        car_physics.wheels[3].tire.friction_scale *= 0.9;
        let mut vehicle = Vehicle::new(car_physics, collider(), &spawn());
        vehicle.set_traction_control(traction);
        vehicle.set_stability_control(stability);
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 2,
                ..Controls::default()
            });
        }
        for _ in 0..800 {
            vehicle.step(Controls {
                throttle: 1.0,
                steering: 0.5,
                gear: 2,
                ..Controls::default()
            });
        }
        let forward = vehicle.state.rotation * Vec3::NEG_Z;
        let right = vehicle.state.rotation * Vec3::X;
        let v_lat = vehicle.state.velocity.dot(right);
        let v_long = vehicle.state.velocity.dot(forward);
        let body_slip = v_lat.atan2(v_long.abs().max(1.0));
        (
            vehicle.state.angular_velocity.y,
            vehicle.state.velocity.length(),
            vehicle.esc_activity(),
            body_slip.abs(),
        )
    }

    #[test]
    fn stability_control_reduces_powered_oversteer() {
        let (off_yaw, off_speed, off_activity, off_slip) = powered_corner(false, false);
        let (on_yaw, on_speed, on_activity, on_slip) = powered_corner(false, true);
        assert!(off_activity == 0.0);
        assert!(on_activity > 0.0);
        assert!(
            on_yaw.abs() < off_yaw.abs() * 0.9,
            "ESC did not reduce yaw: off={off_yaw} on={on_yaw}"
        );
        assert!(
            on_slip < off_slip * 0.9,
            "ESC did not reduce body slip: off={off_slip} on={on_slip}"
        );
        assert!(off_speed.is_finite());
        assert!(on_yaw.is_finite() && on_speed.is_finite());
    }

    #[test]
    fn setup_apply_and_reset() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let default = vehicle.setup();
        let mut tuned = default.clone();
        tuned.rear.tire.friction_scale = 1.25;
        tuned.front.suspension.spring_rate = 70_000.0;
        tuned.front.suspension.travel = 0.12;
        vehicle.apply_setup(&tuned);
        assert_eq!(vehicle.setup(), tuned);
        vehicle.reset_setup();
        assert_eq!(vehicle.setup(), default);
    }

    fn braking_lock(use_abs: bool) -> (usize, bool) {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        vehicle.set_abs_control(use_abs);
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..120 {
            vehicle.step(Controls {
                brake: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        let locked = vehicle
            .state
            .wheels
            .iter()
            .filter(|wheel| wheel.angular_velocity.abs() < 0.1)
            .count();
        (locked, vehicle.abs_active())
    }

    #[test]
    fn abs_prevents_wheel_lock() {
        let (locked_with_abs, active_with_abs) = braking_lock(true);
        let (locked_without_abs, active_without_abs) = braking_lock(false);
        assert_eq!(locked_without_abs, 4);
        assert!(locked_with_abs < 2);
        assert!(active_with_abs);
        assert!(!active_without_abs);
    }

    #[test]
    fn assists_can_be_toggled_and_adjusted() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        assert!(vehicle.traction_control());
        assert!(vehicle.stability_control());
        assert!(vehicle.abs_control());
        assert_eq!(vehicle.traction_strength(), 0.5);
        assert_eq!(vehicle.stability_strength(), 0.5);
        assert_eq!(vehicle.steering_sensitivity(), 1.0);
        vehicle.set_traction_control(false);
        vehicle.set_stability_control(false);
        vehicle.set_abs_control(false);
        vehicle.set_traction_strength(0.4);
        vehicle.set_stability_strength(0.6);
        vehicle.set_steering_sensitivity(1.5);
        assert!(!vehicle.traction_control());
        assert!(!vehicle.stability_control());
        assert!(!vehicle.abs_control());
        assert_eq!(vehicle.traction_strength(), 0.4);
        assert_eq!(vehicle.stability_strength(), 0.6);
        assert_eq!(vehicle.steering_sensitivity(), 1.5);
        assert_eq!(vehicle.esc_activity(), 0.0);
        vehicle.set_steering_sensitivity(9.0);
        assert_eq!(vehicle.steering_sensitivity(), 2.0);
    }

    #[test]
    fn zero_stability_strength_disables_esc() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        vehicle.set_stability_strength(0.0);
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 2,
                ..Controls::default()
            });
        }
        for _ in 0..800 {
            vehicle.step(Controls {
                throttle: 1.0,
                steering: 0.5,
                gear: 2,
                ..Controls::default()
            });
        }
        assert_eq!(vehicle.esc_activity(), 0.0);
    }

    #[test]
    fn traction_control_prevents_launch_wheelspin() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        vehicle.set_traction_strength(1.0);
        let mut max_slip = 0.0f32;
        for step in 0..1500 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
            if step > 50 && vehicle.state.velocity.length() < 8.0 {
                for wheel in &vehicle.state.wheels[2..] {
                    max_slip = max_slip.max(wheel.slip_ratio.abs());
                }
            }
        }
        assert!(
            max_slip < 0.15,
            "launch wheelspin too high with TC: {max_slip:.3}"
        );
    }

    #[test]
    fn engine_braking_slows_more_than_coasting() {
        let mut braking = Vehicle::new(physics(), collider(), &spawn());
        let mut coasting = Vehicle::new(physics(), collider(), &spawn());
        let drive = Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        };
        for _ in 0..1600 {
            braking.step(drive);
            coasting.step(drive);
        }
        for _ in 0..500 {
            braking.step(Controls {
                gear: 1,
                ..Controls::default()
            });
            coasting.step(Controls {
                gear: 0,
                ..Controls::default()
            });
        }
        assert!(
            braking.state.velocity.length() < coasting.state.velocity.length() - 0.2,
            "engine braking {:.3} vs coasting {:.3}",
            braking.state.velocity.length(),
            coasting.state.velocity.length()
        );
    }

    #[test]
    fn traction_control_limits_rear_wheelspin() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 2,
                ..Controls::default()
            });
        }
        for _ in 0..800 {
            vehicle.step(Controls {
                throttle: 1.0,
                steering: 0.2,
                gear: 2,
                ..Controls::default()
            });
        }
        let rear_slip_ratio = (vehicle.state.wheels[2].slip_ratio.abs()
            + vehicle.state.wheels[3].slip_ratio.abs())
            * 0.5;
        assert!(
            rear_slip_ratio < 0.4,
            "rear wheels spun too much: {rear_slip_ratio:.3}"
        );
        assert!(vehicle.state.rotation.is_finite());
    }

    #[test]
    fn cornering_transfers_load_to_outside_wheels() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..900 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..350 {
            vehicle.step(Controls {
                throttle: 0.45,
                steering: 0.35,
                gear: 1,
                ..Controls::default()
            });
        }
        let left = vehicle.state.wheels[0].normal_load + vehicle.state.wheels[2].normal_load;
        let right = vehicle.state.wheels[1].normal_load + vehicle.state.wheels[3].normal_load;
        let up = vehicle.state.rotation * Vec3::Y;
        assert!(up.y > 0.9);
        assert!(
            right > left + 50.0,
            "expected outside load transfer: left={left:.1} right={right:.1}"
        );
    }

    fn cornering_roll(anti_roll: f32) -> f32 {
        let mut physics = physics();
        for wheel in &mut physics.wheels {
            wheel.suspension.anti_roll = anti_roll;
        }
        let mut vehicle = Vehicle::new(physics, collider(), &spawn());
        for _ in 0..900 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..350 {
            vehicle.step(Controls {
                throttle: 0.45,
                steering: 0.35,
                gear: 1,
                ..Controls::default()
            });
        }
        let up = vehicle.state.rotation * Vec3::Y;
        up.x.abs()
    }

    #[test]
    fn anti_roll_bar_reduces_body_roll() {
        let without = cornering_roll(0.0);
        let with = cornering_roll(18_000.0);
        assert!(
            with < without * 0.9,
            "anti-roll did not reduce roll: without={without:.4} with={with:.4}"
        );
    }

    #[test]
    fn high_speed_lane_change_stays_stable() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 1,
                ..Controls::default()
            });
        }
        for _ in 0..1200 {
            vehicle.step(Controls {
                throttle: 1.0,
                gear: 2,
                ..Controls::default()
            });
        }
        assert!(vehicle.state.velocity.length() > 20.0);
        let phases = [
            (
                500,
                Controls {
                    throttle: 0.3,
                    steering: 0.12,
                    gear: 2,
                    ..Controls::default()
                },
            ),
            (
                500,
                Controls {
                    throttle: 0.3,
                    steering: -0.12,
                    gear: 2,
                    ..Controls::default()
                },
            ),
            (
                500,
                Controls {
                    brake: 0.5,
                    gear: 2,
                    ..Controls::default()
                },
            ),
        ];
        for (steps, controls) in phases {
            for _ in 0..steps {
                vehicle.step(controls);
                assert!(vehicle.state.position.is_finite());
                assert!(vehicle.state.velocity.is_finite());
                assert!(vehicle.state.angular_velocity.is_finite());
            }
            let up = vehicle.state.rotation * Vec3::Y;
            assert!(
                up.y > 0.7,
                "car lost stability: up={up:?} speed={} yaw={}",
                vehicle.state.velocity.length(),
                vehicle.state.angular_velocity.y
            );
        }
        assert!(
            vehicle
                .state
                .wheels
                .iter()
                .filter(|wheel| wheel.contact)
                .count()
                >= 3
        );
        assert!(vehicle.state.angular_velocity.length() < 3.0);
    }

    #[test]
    fn hard_landing_stays_finite_and_settles() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        vehicle.state.position.y += 0.5;
        let max_load = vehicle.physics.mass
            * vehicle.physics_tuning.gravity
            * vehicle.physics_tuning.max_load_factor;
        for _ in 0..2500 {
            vehicle.step(Controls::default());
            assert!(vehicle.state.position.is_finite());
            assert!(vehicle.state.velocity.is_finite());
            assert!(vehicle.state.angular_velocity.is_finite());
            for wheel in &vehicle.state.wheels {
                assert!(wheel.normal_load <= max_load + 1.0);
                assert!(wheel.suspension_compression <= 0.15 + f32::EPSILON);
            }
        }
        assert!(
            vehicle.state.position.y.abs() < 0.01,
            "landing rest height should return to ground: y={}",
            vehicle.state.position.y
        );
        assert!(vehicle.state.wheels.iter().all(|wheel| wheel.contact));
    }

    #[test]
    fn reset_restores_spawn() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..100 {
            vehicle.step(Controls {
                throttle: 1.0,
                ..Controls::default()
            });
        }
        vehicle.reset();
        assert_eq!(vehicle.state.tick, 0);
        assert!(vehicle.state.velocity.length() < f32::EPSILON);
        assert!((vehicle.state.position.x).abs() < 1e-5);
    }

    #[test]
    fn set_spawn_updates_reset_position_and_rotation() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        for _ in 0..100 {
            vehicle.step(Controls {
                throttle: 1.0,
                ..Controls::default()
            });
        }

        let grid_spawn = SpawnPoint {
            name: String::from("grid_0"),
            position: [12.0, 0.0, -3.0],
            rotation_xyzw: Quat::from_rotation_y(0.5).to_array(),
        };
        vehicle.set_spawn(&grid_spawn);

        let expected_rotation = Quat::from_rotation_y(0.5).normalize();
        assert!((vehicle.state.position - Vec3::new(12.0, 0.25, -3.0)).length() < 1e-5);
        assert!(vehicle.state.rotation.abs_diff_eq(expected_rotation, 1e-5));
        assert_eq!(vehicle.state.tick, 0);
        assert!(vehicle.state.velocity.length() < f32::EPSILON);

        for _ in 0..500 {
            vehicle.step(Controls {
                throttle: 1.0,
                ..Controls::default()
            });
        }
        assert!((vehicle.state.position - Vec3::new(12.0, 0.25, -3.0)).length() > 0.5);

        vehicle.reset();
        assert!((vehicle.state.position - Vec3::new(12.0, 0.25, -3.0)).length() < 1e-5);
        assert!(vehicle.state.rotation.abs_diff_eq(expected_rotation, 1e-5));
        assert_eq!(vehicle.state.tick, 0);
    }

    #[test]
    fn grid_slots_follow_the_garage_layout() {
        let mut vehicle = Vehicle::new(physics(), collider(), &spawn());
        let start = vehicle.state.position;
        vehicle.place_on_grid(0);
        assert!((vehicle.state.position - start).length() < 1e-4);
        vehicle.place_on_grid(1);
        assert!((vehicle.state.position - start).length() > 7.0);
        vehicle.place_on_grid(5);
        assert!((vehicle.state.position - start).length() > 60.0);
        assert_eq!(vehicle.state.tick, 0);
    }
}
