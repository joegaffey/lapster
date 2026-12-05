use glam::Vec3;
use sim_asset::Pack;
use sim_core::{Controls, TrackCollider, Vehicle};
use sim_types::{CarPhysics, SpawnPoint};
use std::path::PathBuf;

const TARGET_SPEED: f32 = 12.0;
const MAX_ACCEL_STEPS: usize = 3_000;
const STEER_STEPS: usize = 400;
// The drift setup's high steering lock (1.2 rad) saturates the front tires at
// full lock, so compare rotation at a representative mid-range input instead.
const STEER_INPUT: f32 = 0.5;

// Catchability scenario: reach ~15 m/s, kick the tail out with full left lock,
// then catch it with full opposite lock and no throttle. The physical step is
// 500 Hz (see `sim_core::FIXED_DT`).
const CATCH_SPEED: f32 = 15.0;
const CATCH_MAX_ACCEL_STEPS: usize = 6_000;
const INDUCE_STEPS: usize = 250; // ~0.5 s
const RECOVER_STEPS: usize = 750; // ~1.5 s
const RECOVERED_SLIP_LIMIT: f32 = 0.10;

// Sustained drift scenario: reach ~15 m/s, then hold a steady body slip angle
// with a proportional steering controller and a speed/slip throttle controller.
// The physical step is 500 Hz (`sim_core::FIXED_DT`). The gains are tuned for
// the welded (locked) differential: a locked axle builds slip sooner, so the
// target is slightly lower and the controller damps harder to keep it steady.
const SUSTAIN_SPEED: f32 = 15.0;
const SUSTAIN_MAX_ACCEL_STEPS: usize = 6_000;
const SUSTAIN_STEPS: usize = 2_000; // ~4 s
const SUSTAIN_SAMPLE_STEPS: usize = 750; // final ~1.5 s
const TARGET_BODY_SLIP: f32 = 0.35; // ~20 degrees
                                    // Countersteer the front wheels toward the velocity (-slip) and add a little
                                    // extra lock proportional to the slip error to provoke the slide.
const ALIGN_GAIN: f32 = 1.2;
const SLIP_GAIN: f32 = 1.0;
// Throttle holds speed and feeds the drift: more throttle when slip is low.
const THROTTLE_BASE: f32 = 0.35;
const THROTTLE_SPEED_GAIN: f32 = 0.10;
const SLIP_THROTTLE_GAIN: f32 = 0.8;

fn fixture_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn load_car(relative: &str) -> (CarPhysics, f32) {
    let bytes = std::fs::read(fixture_dir(relative)).expect("car pack");
    let pack = Pack::from_bytes(&bytes).expect("car pack failed validation");
    let differential = pack.manifest().differential.unwrap_or(0.0);
    let physics = pack.car_physics_owned().expect("car physics");
    (physics, differential)
}

/// Build a ground-only collider from the minimal track so the two cars run on
/// identical, obstacle-free asphalt.
fn collider_and_spawn() -> (TrackCollider, SpawnPoint) {
    let bytes = std::fs::read(fixture_dir("fixtures/tracks/minimal/pack.sima"))
        .expect("minimal track pack");
    let pack = Pack::from_bytes(&bytes).expect("minimal track pack failed validation");
    let metadata = pack.track_metadata_owned().expect("track metadata");
    let mut collision = pack.track_collision_owned().expect("track collision");
    let asphalt = metadata
        .surfaces
        .iter()
        .find(|surface| surface.name.eq_ignore_ascii_case("asphalt"))
        .expect("asphalt surface")
        .id;
    let mut indices = Vec::new();
    let mut surface_ids = Vec::new();
    for (triangle, surface) in collision.surface_ids.iter().enumerate() {
        if *surface != asphalt {
            continue;
        }
        indices.extend_from_slice(&collision.indices[triangle * 3..triangle * 3 + 3]);
        surface_ids.push(*surface);
    }
    collision.indices = indices;
    collision.surface_ids = surface_ids;
    let collider = TrackCollider::from_collision(&collision, &metadata);
    let spawn = metadata.spawns[0].clone();
    (collider, spawn)
}

fn flat_speed(vehicle: &Vehicle) -> f32 {
    Vec3::new(vehicle.state.velocity.x, 0.0, vehicle.state.velocity.z).length()
}

/// Signed body slip angle from the velocity in the body frame:
/// `atan2(v_lateral, |v_forward|)`. Positive means the nose points left of the
/// velocity (a left-hand drift).
fn body_slip_angle(vehicle: &Vehicle) -> f32 {
    let forward = vehicle.state.rotation * Vec3::NEG_Z;
    let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
    let right = vehicle.state.rotation * Vec3::X;
    let right = Vec3::new(right.x, 0.0, right.z).normalize_or_zero();
    let v_long = vehicle.state.velocity.dot(forward);
    let v_lat = vehicle.state.velocity.dot(right);
    v_lat.atan2(v_long.abs().max(0.1))
}

struct Outcome {
    speed: f32,
    peak_yaw: f32,
    min_up_y: f32,
    finite: bool,
}

fn drive(car: (CarPhysics, f32), collider: TrackCollider, spawn: &SpawnPoint) -> Outcome {
    let (physics, differential) = car;
    let mut vehicle = Vehicle::new(physics, collider, spawn);
    vehicle.set_default_diff_lock(differential);
    vehicle.set_stability_control(false);
    vehicle.set_traction_control(false);

    for _ in 0..MAX_ACCEL_STEPS {
        vehicle.step(Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        });
        if flat_speed(&vehicle) >= TARGET_SPEED {
            break;
        }
    }
    let speed = flat_speed(&vehicle);

    let mut peak_yaw = 0.0f32;
    let mut min_up_y = 1.0f32;
    for _ in 0..STEER_STEPS {
        vehicle.step(Controls {
            throttle: 1.0,
            steering: STEER_INPUT,
            gear: 1,
            ..Controls::default()
        });
        peak_yaw = peak_yaw.max(vehicle.state.angular_velocity.y.abs());
        min_up_y = min_up_y.min((vehicle.state.rotation * Vec3::Y).y);
    }

    let finite = vehicle.state.position.is_finite()
        && vehicle.state.velocity.is_finite()
        && vehicle.state.angular_velocity.is_finite()
        && vehicle.state.rotation.is_finite();

    Outcome {
        speed,
        peak_yaw,
        min_up_y,
        finite,
    }
}

fn rear_slip_angle(vehicle: &Vehicle) -> f32 {
    vehicle.state.wheels[2..]
        .iter()
        .map(|wheel| wheel.slip_angle.abs())
        .fold(0.0, f32::max)
}

fn finite(vehicle: &Vehicle) -> bool {
    vehicle.state.position.is_finite()
        && vehicle.state.velocity.is_finite()
        && vehicle.state.angular_velocity.is_finite()
        && vehicle.state.rotation.is_finite()
}

struct CatchOutcome {
    entry_speed: f32,
    peak_slip: f32,
    recovered_slip: f32,
    min_up_y: f32,
    finite: bool,
}

/// Induce a slide and countersteer out of it without throttle. A forgiving
/// drift tune should let the rear slip angle fall back toward grip.
fn catch_slide(
    car: (CarPhysics, f32),
    collider: TrackCollider,
    spawn: &SpawnPoint,
) -> CatchOutcome {
    let (physics, differential) = car;
    let mut vehicle = Vehicle::new(physics, collider, spawn);
    vehicle.set_default_diff_lock(differential);
    vehicle.set_stability_control(false);
    vehicle.set_traction_control(false);

    for _ in 0..CATCH_MAX_ACCEL_STEPS {
        vehicle.step(Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        });
        if flat_speed(&vehicle) >= CATCH_SPEED {
            break;
        }
    }
    let entry_speed = flat_speed(&vehicle);

    let mut peak_slip = 0.0f32;
    let mut min_up_y = 1.0f32;
    let mut finite_state = finite(&vehicle);

    for _ in 0..INDUCE_STEPS {
        vehicle.step(Controls {
            throttle: 1.0,
            steering: 1.0,
            gear: 1,
            ..Controls::default()
        });
        peak_slip = peak_slip.max(rear_slip_angle(&vehicle));
        min_up_y = min_up_y.min((vehicle.state.rotation * Vec3::Y).y);
        finite_state &= finite(&vehicle);
    }

    let mut recovered_slip = 0.0f32;
    for _ in 0..RECOVER_STEPS {
        vehicle.step(Controls {
            throttle: 0.0,
            steering: -1.0,
            gear: 1,
            ..Controls::default()
        });
        let slip = rear_slip_angle(&vehicle);
        peak_slip = peak_slip.max(slip);
        recovered_slip = slip;
        min_up_y = min_up_y.min((vehicle.state.rotation * Vec3::Y).y);
        finite_state &= finite(&vehicle);
    }

    CatchOutcome {
        entry_speed,
        peak_slip,
        recovered_slip,
        min_up_y,
        finite: finite_state,
    }
}

struct SustainOutcome {
    entry_speed: f32,
    mean_slip: f32,
    std_slip: f32,
    peak_slip: f32,
    mean_speed: f32,
    min_up_y: f32,
    peak_yaw: f32,
    finite: bool,
}

/// Hold a steady drift: the steering controller countersteers toward the
/// velocity and adds lock proportional to the slip error, while the throttle
/// controller holds speed and feeds the slide. A drift compound biased toward
/// lateral grip should let the car sit at this angle under throttle instead of
/// snapping away.
fn sustain_drift(
    car: (CarPhysics, f32),
    collider: TrackCollider,
    spawn: &SpawnPoint,
) -> SustainOutcome {
    let (physics, differential) = car;
    let mut vehicle = Vehicle::new(physics, collider, spawn);
    vehicle.set_default_diff_lock(differential);
    vehicle.set_stability_control(false);
    vehicle.set_traction_control(false);

    for _ in 0..SUSTAIN_MAX_ACCEL_STEPS {
        vehicle.step(Controls {
            throttle: 1.0,
            gear: 1,
            ..Controls::default()
        });
        if flat_speed(&vehicle) >= SUSTAIN_SPEED {
            break;
        }
    }
    let entry_speed = flat_speed(&vehicle);

    let mut min_up_y = 1.0f32;
    let mut peak_yaw = 0.0f32;
    let mut finite_state = finite(&vehicle);
    let mut slip_sum = 0.0f32;
    let mut slip_sq_sum = 0.0f32;
    let mut peak_slip = 0.0f32;
    let mut speed_sum = 0.0f32;
    let mut samples = 0usize;

    for step in 0..SUSTAIN_STEPS {
        let slip = body_slip_angle(&vehicle);
        let speed = flat_speed(&vehicle);

        // Positive steering provokes a left-hand slide; negative is countersteer.
        let steering =
            (-ALIGN_GAIN * slip + SLIP_GAIN * (TARGET_BODY_SLIP - slip)).clamp(-1.0, 1.0);
        let throttle = (THROTTLE_BASE
            + THROTTLE_SPEED_GAIN * (SUSTAIN_SPEED - speed)
            + SLIP_THROTTLE_GAIN * (TARGET_BODY_SLIP - slip))
            .clamp(0.0, 1.0);

        vehicle.step(Controls {
            throttle,
            steering,
            gear: 1,
            ..Controls::default()
        });

        min_up_y = min_up_y.min((vehicle.state.rotation * Vec3::Y).y);
        peak_yaw = peak_yaw.max(vehicle.state.angular_velocity.y.abs());
        finite_state &= finite(&vehicle);

        if step >= SUSTAIN_STEPS - SUSTAIN_SAMPLE_STEPS {
            let sampled = body_slip_angle(&vehicle).abs();
            slip_sum += sampled;
            slip_sq_sum += sampled * sampled;
            peak_slip = peak_slip.max(sampled);
            speed_sum += flat_speed(&vehicle);
            samples += 1;
        }
    }

    let mean_slip = slip_sum / samples as f32;
    let variance = (slip_sq_sum / samples as f32 - mean_slip * mean_slip).max(0.0);
    let mean_speed = speed_sum / samples as f32;

    SustainOutcome {
        entry_speed,
        mean_slip,
        std_slip: variance.sqrt(),
        peak_slip,
        mean_speed,
        min_up_y,
        peak_yaw,
        finite: finite_state,
    }
}

#[test]
fn drift_rx7_holds_a_sustained_drift() {
    let (collider, spawn) = collider_and_spawn();
    let outcome = sustain_drift(
        load_car("fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima"),
        collider,
        &spawn,
    );

    eprintln!(
        "sustain: entry_speed={:.2} mean_slip={:.3} std_slip={:.3} peak_slip={:.3} \
         mean_speed={:.2} peak_yaw={:.3} min_up_y={:.2} finite={}",
        outcome.entry_speed,
        outcome.mean_slip,
        outcome.std_slip,
        outcome.peak_slip,
        outcome.mean_speed,
        outcome.peak_yaw,
        outcome.min_up_y,
        outcome.finite,
    );

    assert!(
        outcome.entry_speed > 12.0,
        "drift car did not reach the target speed: {}",
        outcome.entry_speed
    );
    assert!(outcome.finite, "drift car left finite state while drifting");
    assert!(
        outcome.min_up_y > 0.5,
        "drift car tipped over: min_up_y={}",
        outcome.min_up_y
    );
    assert!(
        outcome.mean_speed > 8.0,
        "drift car stopped moving: mean_speed={}",
        outcome.mean_speed
    );
    assert!(
        (0.25..=0.65).contains(&outcome.mean_slip),
        "drift car did not hold a sustained slip angle: mean_slip={} std={} peak={}",
        outcome.mean_slip,
        outcome.std_slip,
        outcome.peak_slip
    );
    assert!(
        outcome.std_slip < 0.18,
        "drift was not steady: mean_slip={} std={} peak={}",
        outcome.mean_slip,
        outcome.std_slip,
        outcome.peak_slip
    );
}

#[test]
fn drift_rx7_can_catch_a_slide() {
    let (collider, spawn) = collider_and_spawn();
    let outcome = catch_slide(
        load_car("fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima"),
        collider,
        &spawn,
    );

    eprintln!(
        "catch: entry_speed={:.2} peak_rear_slip={:.3} recovered_rear_slip={:.3} \
         min_up_y={:.2} finite={}",
        outcome.entry_speed,
        outcome.peak_slip,
        outcome.recovered_slip,
        outcome.min_up_y,
        outcome.finite,
    );

    assert!(
        outcome.entry_speed > 12.0,
        "drift car did not reach the catch speed: {}",
        outcome.entry_speed
    );
    assert!(
        outcome.peak_slip > RECOVERED_SLIP_LIMIT,
        "drift car did not induce a slide: peak_rear_slip={}",
        outcome.peak_slip
    );
    assert!(
        outcome.finite,
        "drift car left finite state while catching a slide"
    );
    assert!(
        outcome.min_up_y > 0.5,
        "drift car tipped over while catching a slide: min_up_y={}",
        outcome.min_up_y
    );
    assert!(
        outcome.recovered_slip < RECOVERED_SLIP_LIMIT,
        "rear slip did not recover after countersteer: peak={} recovered={}",
        outcome.peak_slip,
        outcome.recovered_slip
    );
}

#[test]
fn drift_rx7_rotates_more_than_stock() {
    let (collider, spawn) = collider_and_spawn();
    let stock = drive(
        load_car("fixtures/cars/mazda-rx7/mazda-rx7.sima"),
        collider.clone(),
        &spawn,
    );
    let drift = drive(
        load_car("fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima"),
        collider,
        &spawn,
    );

    eprintln!(
        "stock: speed={:.2} peak_yaw={:.3} min_up_y={:.2} finite={}\n\
         drift: speed={:.2} peak_yaw={:.3} min_up_y={:.2} finite={}",
        stock.speed,
        stock.peak_yaw,
        stock.min_up_y,
        stock.finite,
        drift.speed,
        drift.peak_yaw,
        drift.min_up_y,
        drift.finite,
    );

    assert!(stock.finite, "stock car left finite state");
    assert!(drift.finite, "drift car left finite state");
    assert!(
        stock.min_up_y > 0.5,
        "stock car tipped over: min_up_y={}",
        stock.min_up_y
    );
    assert!(
        drift.min_up_y > 0.5,
        "drift car tipped over: min_up_y={}",
        drift.min_up_y
    );
    assert!(
        stock.speed > 8.0 && drift.speed > 8.0,
        "cars did not reach a comparable speed: stock={} drift={}",
        stock.speed,
        drift.speed
    );
    assert!(
        (stock.speed - drift.speed).abs() / stock.speed < 0.25,
        "cars were not at a comparable speed: stock={} drift={}",
        stock.speed,
        drift.speed
    );
    assert!(
        drift.peak_yaw > stock.peak_yaw * 1.05,
        "drift car should yaw more than stock: stock={} drift={}",
        stock.peak_yaw,
        drift.peak_yaw
    );
}
