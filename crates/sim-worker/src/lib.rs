use glam::{Quat, Vec3};
use sim_core::contact::{kinematic_body_from_vehicle, resolve_kinematic_contact, KinematicBody};
use sim_core::{
    resolve_car_contact_with_slots, AiDriver, AiPace, CollisionBox, Controls, PhysicsTuning,
    RaceTracker, TrackCollider, Vehicle, FIXED_DT,
};
use sim_types::snapshot_state as state;
use sim_types::{CarTuning, RaceData, SpawnPoint, SNAPSHOT_STATE_FLOATS};
use wasm_bindgen::prelude::*;

const MAX_AI: u32 = 9;
/// At 500 Hz, one contact event per unordered pair per 100 ms.
const CONTACT_COOLDOWN_TICKS: u64 = 50;

/// Maximum remote proxy slots accepted from the web transport. Matches the
/// Drive viewer's remote rig budget rather than the AI field size.
const MAX_REMOTE_PROXIES: u32 = 8;
/// A remote pose older than this (250 ms at 500 Hz) is not collidable. The web
/// side normally sends `fresh: false` first; this is a worker-side backstop for
/// a feed that stops without saying so.
const REMOTE_STALE_TICKS: u64 = 125;
/// Bound on constant-velocity projection between 30-60 Hz proxy updates.
const REMOTE_MAX_EXTRAPOLATION_TICKS: u64 = 50;
/// Suppress repeated impulses against a sustained proxy contact for 20 ms.
/// Position separation still runs during the cooldown.
const REMOTE_IMPULSE_COOLDOWN_TICKS: u64 = 10;
/// Safety cap on one proxy contact's local velocity change. A stale proxy can
/// otherwise keep applying a large impulse over consecutive ticks.
const REMOTE_CONTACT_DV_CAP: f32 = 20.0;
/// Safety cap on one proxy contact's local angular velocity change.
const REMOTE_CONTACT_DW_CAP: f32 = 3.0;

#[derive(Debug, Clone, Copy)]
struct ContactEvent {
    a: u32,
    b: u32,
    point: [f32; 3],
    normal: [f32; 3],
    speed: f32,
    tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RacePhase {
    Free,
    Held,
    Running,
}

/// Whether remote cars are observation-only or collidable kinematic proxies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RemoteContactMode {
    /// No physical response from remote cars (the existing ghost behaviour).
    Observe,
    /// Resolve local contact against fresh remote proxies every fixed tick.
    #[default]
    Proxy,
}

impl RemoteContactMode {
    fn label(self) -> &'static str {
        match self {
            Self::Observe => "observe",
            Self::Proxy => "proxy",
        }
    }
}

/// One remote car pose received from the web side. The pose is the rendered
/// interpolated pose; the worker projects it forward between updates.
#[derive(Debug, Clone, Copy)]
struct RemoteProxy {
    /// Viewer/world rig slot (distinct from the local car).
    slot: u32,
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
    angular_velocity: Vec3,
    /// Local vehicle tick when this update arrived.
    updated_tick: u64,
    fresh: bool,
}

impl RemoteProxy {
    /// Pose projected to `tick`, bounded so a missed update cannot fling the
    /// proxy across the track.
    fn body_at(&self, vehicle: &Vehicle, tick: u64) -> KinematicBody {
        let age = tick.saturating_sub(self.updated_tick);
        let seconds = (age.min(REMOTE_MAX_EXTRAPOLATION_TICKS) as f32) * FIXED_DT;
        let rotation = self.rotation * Quat::from_scaled_axis(self.angular_velocity * seconds);
        kinematic_body_from_vehicle(
            vehicle,
            self.position + self.velocity * seconds,
            rotation,
            self.velocity,
            self.angular_velocity,
            tick,
        )
    }
}

/// Remote proxy list plus the two rate limits that keep a stale proxy from
/// over-responding. Defaults are `Proxy` with no proxies, so it stays inert
/// until proxies are fed.
#[derive(Debug, Clone, Default)]
struct RemoteContactState {
    mode: RemoteContactMode,
    proxies: Vec<RemoteProxy>,
    /// Last tick an impulse was applied, keyed by proxy slot.
    impulse_cooldowns: Vec<(u32, u64)>,
}

impl RemoteContactState {
    fn clear(&mut self) {
        self.proxies.clear();
        self.impulse_cooldowns.clear();
    }
}

/// Per-AI-car base physics, collision footprint, and gearbox shift points.
///
/// Each AI slot is built from its own car pack, so same-category grids can mix
/// models. Driver aids such as traction control remain global.
#[derive(Clone)]
struct AiCarSetup {
    physics: sim_types::CarPhysics,
    collision_box: CollisionBox,
    upshift_rpm: f32,
    downshift_rpm: f32,
    max_gear: i32,
    diff_lock: f32,
}

impl AiCarSetup {
    fn from_physics(
        physics: sim_types::CarPhysics,
        collision_box: CollisionBox,
        diff_lock: f32,
    ) -> Self {
        let redline = physics.engine.redline_rpm;
        let idle = physics.engine.idle_rpm;
        let max_gear = physics.drivetrain.gear_ratios.len() as i32;
        let upshift_rpm = idle + (redline - idle) * 0.85;
        let downshift_rpm = idle + (redline - idle) * 0.3;
        Self {
            physics,
            collision_box,
            upshift_rpm,
            downshift_rpm,
            max_gear,
            diff_lock,
        }
    }
}

struct AiCar {
    vehicle: Vehicle,
    tracker: RaceTracker,
    driver: AiDriver,
    last_throttle: f32,
    last_brake: f32,
}

impl AiCar {
    fn new(
        setup: AiCarSetup,
        collider: TrackCollider,
        race: &RaceData,
        start_grid: &[SpawnPoint],
        index: usize,
        pace: AiPace,
    ) -> Option<Self> {
        let grid_spawn = start_grid.get(index + 1)?;
        let tracker = RaceTracker::new(race);
        let spawn = oriented_spawn(&tracker, grid_spawn);
        let AiCarSetup {
            physics,
            collision_box,
            upshift_rpm,
            downshift_rpm,
            max_gear,
            diff_lock,
        } = setup;
        let driver = AiDriver::new(upshift_rpm, downshift_rpm, max_gear, pace);
        let mut vehicle = Vehicle::new(physics, collider, &spawn);
        vehicle.set_collision_box(collision_box);
        vehicle.set_default_diff_lock(diff_lock);
        let mut car = Self {
            vehicle,
            tracker,
            driver,
            last_throttle: 0.0,
            last_brake: 0.0,
        };
        car.sync_tracker();
        Some(car)
    }

    fn place_on_grid(&mut self, base: &SpawnPoint) {
        let spawn = oriented_spawn(&self.tracker, base);
        self.vehicle.set_spawn(&spawn);
        self.driver.reset();
        self.last_throttle = 0.0;
        self.last_brake = 0.0;
        self.tracker.reset();
        self.sync_tracker();
    }

    fn arm_grid_start(&mut self) {
        self.tracker.arm_grid_start();
        self.sync_tracker();
    }

    fn step(&mut self, phase: RacePhase) {
        self.sync_tracker();
        let controls = if phase == RacePhase::Held {
            Controls::default()
        } else {
            let driving = self.driver.controls(&self.vehicle.state, &self.tracker);
            race_controls(phase, driving)
        };
        self.last_throttle = controls.throttle;
        self.last_brake = controls.brake;
        self.vehicle.step(controls);
    }

    fn settle_step(&mut self) {
        self.vehicle.step(Controls::default());
        self.sync_tracker();
    }

    fn sync_tracker(&mut self) {
        self.tracker
            .update(self.vehicle.state.position, self.vehicle.state.tick);
    }

    fn reset(&mut self) {
        self.vehicle.reset();
        self.tracker.reset();
        self.driver.reset();
        self.last_throttle = 0.0;
        self.last_brake = 0.0;
        self.sync_tracker();
    }
}

#[wasm_bindgen]
pub struct Simulation {
    vehicle: Vehicle,
    last_throttle: f32,
    last_brake: f32,
    ai_cars: Vec<AiCar>,
    race: Option<RaceData>,
    start_grid: Vec<SpawnPoint>,
    race_phase: RacePhase,
    race_laps: u32,
    contacts: Vec<ContactEvent>,
    contact_cooldowns: Vec<(u32, u32, u64)>,
    remote_contact: RemoteContactState,
}

#[wasm_bindgen]
impl Simulation {
    #[wasm_bindgen(constructor)]
    pub fn new(
        track_pack_bytes: &[u8],
        player_car_pack_bytes: &[u8],
        ai_car_packs: js_sys::Array,
        ai_pace: u32,
    ) -> Result<Simulation, JsValue> {
        let track_bytes = track_pack_bytes.to_vec();
        let track_pack = sim_asset::Pack::from_bytes(&track_bytes).map_err(js_error)?;
        if track_pack.kind() != sim_types::AssetKind::Track {
            return Err(JsValue::from_str("expected a track pack"));
        }
        let track_collision = track_pack.track_collision_owned().map_err(js_error)?;
        let track_metadata = track_pack.track_metadata_owned().map_err(js_error)?;
        let start_grid = track_metadata.start_grid.clone();
        let race = track_pack.track_race_owned().map_err(js_error)?;
        drop(track_pack);

        let player_setup = car_setup_from_pack(player_car_pack_bytes)?;
        let AiCarSetup {
            physics: player_physics,
            collision_box: player_collision_box,
            diff_lock: player_diff_lock,
            ..
        } = player_setup;

        let mut spawn = track_metadata
            .spawns
            .first()
            .cloned()
            .ok_or_else(|| JsValue::from_str("track has no spawn point"))?;
        let spawn_rotation = spawn_rotation(&spawn);
        spawn.rotation_xyzw =
            (Quat::from_rotation_y(std::f32::consts::PI) * spawn_rotation).to_array();
        let collider = TrackCollider::from_collision(&track_collision, &track_metadata);
        let mut vehicle = Vehicle::new(player_physics, collider.clone(), &spawn);
        vehicle.set_collision_box(player_collision_box);
        vehicle.set_default_diff_lock(player_diff_lock);

        let pace = AiPace::from_index(ai_pace);
        let available = if race.is_some() {
            start_grid.len().saturating_sub(1)
        } else {
            0
        };
        let ai_total = ai_slot_count(ai_car_packs.length() as usize, available);

        let mut ai_cars = Vec::with_capacity(ai_total);
        if let Some(race) = race.as_ref() {
            for index in 0..ai_total {
                let value = ai_car_packs.get(index as u32);
                let bytes = js_sys::Uint8Array::new(&value).to_vec();
                let setup = car_setup_from_pack(&bytes)?;
                let Some(car) = AiCar::new(setup, collider.clone(), race, &start_grid, index, pace)
                else {
                    break;
                };
                ai_cars.push(car);
            }
        }

        let mut simulation = Simulation {
            vehicle,
            last_throttle: 0.0,
            last_brake: 0.0,
            ai_cars,
            race,
            start_grid,
            race_phase: RacePhase::Free,
            race_laps: 0,
            contacts: Vec::new(),
            contact_cooldowns: Vec::new(),
            remote_contact: RemoteContactState::default(),
        };
        simulation.settle();
        Ok(simulation)
    }

    pub fn step(
        &mut self,
        throttle: f32,
        brake: f32,
        steering: f32,
        gear: i32,
        clutch: f32,
        handbrake: f32,
    ) {
        let controls = if self.race_phase == RacePhase::Held {
            Controls::default()
        } else {
            Controls {
                steering,
                throttle,
                brake,
                clutch,
                gear,
                handbrake,
            }
        };
        self.last_throttle = controls.throttle;
        self.last_brake = controls.brake;
        self.vehicle.step(controls);
        let phase = self.race_phase;
        for ai in &mut self.ai_cars {
            ai.step(phase);
        }
        self.resolve_contacts();
        self.resolve_remote_contacts();
    }

    pub fn simulate(
        &mut self,
        seconds: f32,
        throttle: f32,
        brake: f32,
        steering: f32,
        gear: i32,
    ) -> f64 {
        let steps = ((seconds.clamp(0.0, 120.0) / FIXED_DT) as u32).min(60_000);
        let controls = if self.race_phase == RacePhase::Held {
            Controls::default()
        } else {
            Controls {
                steering,
                throttle,
                brake,
                clutch: 0.0,
                gear,
                handbrake: 0.0,
            }
        };
        self.last_throttle = controls.throttle;
        self.last_brake = controls.brake;
        let phase = self.race_phase;
        for _ in 0..steps {
            self.vehicle.step(controls);
            for ai in &mut self.ai_cars {
                ai.step(phase);
            }
            self.resolve_contacts();
            self.resolve_remote_contacts();
        }
        self.vehicle.state.tick as f64
    }

    pub fn reset(&mut self) {
        self.vehicle.reset();
        self.last_throttle = 0.0;
        self.last_brake = 0.0;
        for ai in &mut self.ai_cars {
            ai.reset();
        }
        self.remote_contact.clear();
        self.settle();
        self.clear_contacts();
    }

    pub fn place_on_grid(&mut self, slot: usize) {
        self.vehicle.place_on_grid(slot);
        self.last_throttle = 0.0;
        self.last_brake = 0.0;
        for ai in &mut self.ai_cars {
            ai.reset();
        }
        self.remote_contact.clear();
        self.settle();
        self.clear_contacts();
    }

    /// Places the player and AI on the track's unified start grid.
    ///
    /// The player uses `TrackMetadata.start_grid[slot]`; AI fill the lowest
    /// start-grid slots in order, skipping the player's slot. With race data the
    /// headings come from the nearest layout tangent until track-ed grid
    /// rotations are fixed (TD-0021), and the lateral offset is clamped toward
    /// the centreline by [`RaceTracker::grid_spawn`]. Without race data the
    /// authored grid pose is used. An empty start grid falls back to the
    /// garage-bay `place_on_grid` layout. When race data is present the cars are
    /// held and grid starts armed after settling, so the first forward
    /// start/finish crossing begins lap 1 without incrementing.
    pub fn place_on_start_grid(&mut self, slot: u32) {
        let player_slot = slot as usize;
        let Some(player_grid) = self.start_grid.get(player_slot).cloned() else {
            if self.start_grid.is_empty() {
                self.place_on_grid(player_slot);
            }
            return;
        };
        let has_race = self.race.is_some();
        let player_spawn = if let Some(race) = self.race.as_ref() {
            let layout_tracker = RaceTracker::new(race);
            oriented_spawn(&layout_tracker, &player_grid)
        } else {
            player_grid
        };
        self.vehicle.set_spawn(&player_spawn);
        self.last_throttle = 0.0;
        self.last_brake = 0.0;

        let start_grid = &self.start_grid;
        let mut next_grid = 0usize;
        for ai in &mut self.ai_cars {
            while next_grid == player_slot {
                next_grid += 1;
            }
            if let Some(grid) = start_grid.get(next_grid) {
                ai.place_on_grid(grid);
            } else {
                ai.reset();
            }
            next_grid += 1;
        }

        if has_race {
            self.race_phase = RacePhase::Held;
            self.race_laps = 0;
        }
        self.remote_contact.clear();
        self.settle();
        if has_race {
            for ai in &mut self.ai_cars {
                ai.arm_grid_start();
            }
        }
        self.clear_contacts();
    }

    /// Alias for [`Simulation::place_on_start_grid`] kept for race mode.
    pub fn place_on_race_grid(&mut self, slot: u32) {
        self.place_on_start_grid(slot);
    }

    /// Starts the race and stores the lap limit.
    pub fn start_race(&mut self, laps: u32) {
        self.race_laps = laps.max(1);
        self.race_phase = RacePhase::Running;
        self.clear_contacts();
    }

    /// Selects whether remote cars are observation-only (`observe`) or
    /// collidable kinematic proxies (`proxy`). Any other value is `observe`.
    pub fn set_remote_contact_mode(&mut self, mode: &str) {
        self.remote_contact.mode = if mode.eq_ignore_ascii_case("proxy") {
            RemoteContactMode::Proxy
        } else {
            RemoteContactMode::Observe
        };
    }

    /// Replaces the collidable remote proxy list from a JSON array.
    ///
    /// Each entry carries the currently rendered pose and velocity for one
    /// remote rig slot and a `fresh` flag. Malformed entries are skipped, and
    /// slots beyond [`MAX_REMOTE_PROXIES`] are ignored. The list is replaced
    /// wholesale, so omitting a slot (a player leaving) removes its proxy.
    pub fn update_remote_proxies(&mut self, json: &str) -> Result<(), JsValue> {
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|error| JsValue::from_str(&format!("invalid remote proxies: {error}")))?;
        let Some(entries) = value.as_array() else {
            return Err(JsValue::from_str("remote proxies must be a JSON array"));
        };
        let tick = self.vehicle.state.tick;
        let mut proxies = Vec::with_capacity(entries.len().min(MAX_REMOTE_PROXIES as usize));
        for entry in entries.iter().take(MAX_REMOTE_PROXIES as usize) {
            let Some(proxy) = remote_proxy_from_json(entry, tick) else {
                continue;
            };
            if proxies
                .iter()
                .any(|existing: &RemoteProxy| existing.slot == proxy.slot)
            {
                continue;
            }
            proxies.push(proxy);
        }
        self.remote_contact.proxies = proxies;
        let slots: Vec<u32> = self
            .remote_contact
            .proxies
            .iter()
            .map(|proxy| proxy.slot)
            .collect();
        self.remote_contact
            .impulse_cooldowns
            .retain(|(slot, _)| slots.contains(slot));
        Ok(())
    }

    /// Number of remote proxies currently stored, fresh or stale.
    pub fn remote_proxy_count(&self) -> u32 {
        self.remote_contact.proxies.len() as u32
    }

    /// Active remote contact mode as a string for diagnostics.
    pub fn remote_contact_mode(&self) -> String {
        self.remote_contact.mode.label().to_owned()
    }

    /// Small renderer-facing status snapshot: one entry per proxy.
    pub fn remote_status(&self) -> String {
        let tick = self.vehicle.state.tick;
        let status: Vec<_> = self
            .remote_contact
            .proxies
            .iter()
            .map(|proxy| {
                let age = tick.saturating_sub(proxy.updated_tick);
                let colliding = self
                    .remote_contact
                    .impulse_cooldowns
                    .iter()
                    .find(|(slot, _)| *slot == proxy.slot)
                    .is_some_and(|(_, last)| {
                        tick.saturating_sub(*last) <= REMOTE_IMPULSE_COOLDOWN_TICKS
                    });
                serde_json::json!({
                    "slot": proxy.slot,
                    "fresh": proxy.fresh && age <= REMOTE_STALE_TICKS,
                    "age_ms": age as f64 * FIXED_DT as f64 * 1000.0,
                    "colliding": colliding,
                })
            })
            .collect();
        serde_json::to_string(&status).unwrap_or_else(|_| String::from("[]"))
    }

    /// Drains pending car-to-car contact events as a JSON array.
    ///
    /// The array is empty (`[]`) when no contact occurred since the last drain.
    pub fn drain_contacts(&mut self) -> String {
        let contacts = std::mem::take(&mut self.contacts);
        if contacts.is_empty() {
            return String::from("[]");
        }
        let events = contacts
            .iter()
            .map(|contact| {
                serde_json::json!({
                    "a": contact.a,
                    "b": contact.b,
                    "point": contact.point,
                    "normal": contact.normal,
                    "speed": contact.speed,
                    "tick": contact.tick,
                })
            })
            .collect::<Vec<_>>();
        serde_json::to_string(&events).unwrap_or_else(|_| String::from("[]"))
    }

    /// Returns one AI car's [`sim_types::RaceState`] as JSON.
    ///
    /// An invalid index returns `{"available":false}`. Otherwise the object
    /// includes `available: true` and every `RaceState` field.
    pub fn ai_race_state(&self, index: u32) -> String {
        race_state_json(self.ai_cars.get(index as usize).map(|ai| &ai.tracker))
    }

    pub fn ai_count(&self) -> u32 {
        self.ai_cars.len() as u32
    }

    pub fn ai_snapshot(&self, index: u32) -> Vec<f32> {
        match self.ai_cars.get(index as usize) {
            Some(ai) => snapshot_for(&ai.vehicle, ai.last_throttle, ai.last_brake),
            None => vec![0.0f32; SNAPSHOT_STATE_FLOATS],
        }
    }

    fn clear_contacts(&mut self) {
        self.contacts.clear();
        self.contact_cooldowns.clear();
        self.remote_contact.impulse_cooldowns.clear();
    }

    /// Pushes a contact event unless the pair already emitted within the
    /// 100 ms event cooldown. Cooldowns are shared by AI and remote proxies;
    /// a session has one or the other, and remote pairs use slot ids above the
    /// local car so they cannot alias an AI pair.
    fn push_contact_event(
        &mut self,
        a: u32,
        b: u32,
        point: Vec3,
        normal: Vec3,
        speed: f32,
        tick: u64,
    ) {
        let a = a.min(b);
        let b = a.max(b);
        let last = self
            .contact_cooldowns
            .iter()
            .find(|(ca, cb, _)| *ca == a && *cb == b)
            .map(|(_, _, last)| *last);
        if let Some(last) = last {
            if tick.saturating_sub(last) < CONTACT_COOLDOWN_TICKS {
                return;
            }
        }
        self.contacts.push(ContactEvent {
            a,
            b,
            point: point.to_array(),
            normal: normal.to_array(),
            speed,
            tick,
        });
        if let Some(entry) = self
            .contact_cooldowns
            .iter_mut()
            .find(|(ca, cb, _)| *ca == a && *cb == b)
        {
            entry.2 = tick;
        } else {
            self.contact_cooldowns.push((a, b, tick));
        }
    }

    /// Resolves car-to-car contact for the player and every AI in slot order.
    ///
    /// Player slot `0` is paired with each AI slot `index + 1`, then AI pairs
    /// are resolved in ascending order. The loop is `O(n^2)` and does not
    /// hard-code the AI count. Events are rate limited per unordered pair.
    fn resolve_contacts(&mut self) {
        if self.ai_cars.is_empty() {
            return;
        }
        let mut found = Vec::new();
        {
            let (player, ai_cars) = (&mut self.vehicle, &mut self.ai_cars);
            for (index, ai) in ai_cars.iter_mut().enumerate() {
                if let Some(contact) =
                    resolve_car_contact_with_slots(player, &mut ai.vehicle, 0, index as u32 + 1)
                {
                    found.push(contact);
                }
            }
            for first in 0..ai_cars.len() {
                for second in (first + 1)..ai_cars.len() {
                    let (left, right) = ai_cars.split_at_mut(second);
                    if let Some(contact) = resolve_car_contact_with_slots(
                        &mut left[first].vehicle,
                        &mut right[0].vehicle,
                        first as u32 + 1,
                        second as u32 + 1,
                    ) {
                        found.push(contact);
                    }
                }
            }
        }

        for contact in found {
            self.push_contact_event(
                contact.a,
                contact.b,
                contact.point,
                contact.normal,
                contact.relative_speed,
                contact.tick,
            );
        }
    }

    /// Resolves the local car against every fresh remote proxy.
    ///
    /// Remote cars never receive a response. A proxy older than 250 ms or
    /// marked stale by the web side is skipped. Impulses are capped and rate
    /// limited per pair; during the cooldown the resolver still separates the
    /// boxes but its velocity/angular response is discarded.
    fn resolve_remote_contacts(&mut self) {
        if self.remote_contact.mode != RemoteContactMode::Proxy
            || self.remote_contact.proxies.is_empty()
        {
            return;
        }
        let tick = self.vehicle.state.tick;
        let bodies: Vec<(u32, KinematicBody)> = self
            .remote_contact
            .proxies
            .iter()
            .filter(|proxy| {
                proxy.fresh && tick.saturating_sub(proxy.updated_tick) <= REMOTE_STALE_TICKS
            })
            .map(|proxy| (proxy.slot, proxy.body_at(&self.vehicle, tick)))
            .collect();

        for (slot, body) in bodies {
            let cooling = self
                .remote_contact
                .impulse_cooldowns
                .iter()
                .find(|(entry_slot, _)| *entry_slot == slot)
                .is_some_and(|(_, last)| {
                    tick.saturating_sub(*last) < REMOTE_IMPULSE_COOLDOWN_TICKS
                });
            let prior_velocity = self.vehicle.state.velocity;
            let prior_angular = self.vehicle.state.angular_velocity;
            let Some(contact) = resolve_kinematic_contact(&mut self.vehicle, &body) else {
                continue;
            };
            if cooling {
                // Separation already happened; do not stack another impulse.
                self.vehicle.state.velocity = prior_velocity;
                self.vehicle.state.angular_velocity = prior_angular;
            } else {
                cap_contact_response(&mut self.vehicle, prior_velocity, prior_angular);
                self.remote_contact
                    .impulse_cooldowns
                    .retain(|(entry_slot, _)| *entry_slot != slot);
                self.remote_contact.impulse_cooldowns.push((slot, tick));
            }
            // Slot 0 is the local car; remote event slots start above it so
            // they never alias the player.
            self.push_contact_event(
                0,
                slot + 1,
                contact.point,
                contact.normal,
                contact.relative_speed,
                contact.tick,
            );
        }
    }

    fn settle(&mut self) {
        for _ in 0..500 {
            self.vehicle.step(Controls::default());
            for ai in &mut self.ai_cars {
                ai.settle_step();
            }
        }
    }

    pub fn tick(&self) -> f64 {
        self.vehicle.state.tick as f64
    }

    pub fn setup(&self) -> String {
        serde_json::to_string(&self.vehicle.setup()).unwrap_or_default()
    }

    pub fn default_setup(&self) -> String {
        serde_json::to_string(&self.vehicle.default_setup()).unwrap_or_default()
    }

    /// Applies a global physics tuning to the player and every AI car.
    ///
    /// This is a developer-wide model tuning, not a per-car setup. Each car's
    /// base physics still comes from its own pack.
    pub fn apply_physics_tuning(&mut self, json: &str) -> Result<f64, JsValue> {
        let tuning: PhysicsTuning = serde_json::from_str(json)
            .map_err(|error| JsValue::from_str(&format!("invalid physics tuning: {error}")))?;
        self.vehicle.set_physics_tuning(&tuning);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_physics_tuning(&tuning);
        }
        self.reset();
        Ok(self.tick())
    }

    /// Applies a car setup to the player only.
    ///
    /// A single setup must not overwrite different AI base cars, so AI slots
    /// keep the physics from their own packs.
    pub fn apply_setup(&mut self, json: &str) -> Result<String, JsValue> {
        let tuning: CarTuning = serde_json::from_str(json)
            .map_err(|error| JsValue::from_str(&format!("invalid setup: {error}")))?;
        self.vehicle.apply_setup(&tuning);
        Ok(self.setup())
    }

    /// Restores the player's setup defaults only. AI base cars are untouched.
    pub fn reset_setup(&mut self) -> String {
        self.vehicle.reset_setup();
        self.setup()
    }

    pub fn set_traction_control(&mut self, enabled: bool) {
        self.vehicle.set_traction_control(enabled);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_traction_control(enabled);
        }
    }

    pub fn set_traction_strength(&mut self, strength: f32) {
        self.vehicle.set_traction_strength(strength);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_traction_strength(strength);
        }
    }

    pub fn set_abs_control(&mut self, enabled: bool) {
        self.vehicle.set_abs_control(enabled);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_abs_control(enabled);
        }
    }

    pub fn set_stability_control(&mut self, enabled: bool) {
        self.vehicle.set_stability_control(enabled);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_stability_control(enabled);
        }
    }

    pub fn set_stability_strength(&mut self, strength: f32) {
        self.vehicle.set_stability_strength(strength);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_stability_strength(strength);
        }
    }

    pub fn set_steering_sensitivity(&mut self, sensitivity: f32) {
        self.vehicle.set_steering_sensitivity(sensitivity);
        for ai in &mut self.ai_cars {
            ai.vehicle.set_steering_sensitivity(sensitivity);
        }
    }

    /// Toggles the player's direct steering input mode. AI cars keep the
    /// normal speed-sensitive falloff.
    pub fn set_player_direct_steering(&mut self, enabled: bool) {
        self.vehicle.set_direct_steering(enabled);
    }

    pub fn snapshot(&self) -> Vec<f32> {
        snapshot_for(&self.vehicle, self.last_throttle, self.last_brake)
    }
}

/// Caps one proxy contact's local velocity/angular change in place while
/// preserving the direction of the response.
fn cap_contact_response(vehicle: &mut Vehicle, prior_velocity: Vec3, prior_angular: Vec3) {
    let dv = vehicle.state.velocity - prior_velocity;
    let dw = vehicle.state.angular_velocity - prior_angular;
    let dv_length = dv.length();
    let dw_length = dw.length();
    let scale = if dv_length > REMOTE_CONTACT_DV_CAP {
        REMOTE_CONTACT_DV_CAP / dv_length
    } else if dw_length > REMOTE_CONTACT_DW_CAP {
        REMOTE_CONTACT_DW_CAP / dw_length
    } else {
        return;
    };
    vehicle.state.velocity = prior_velocity + dv * scale;
    vehicle.state.angular_velocity = prior_angular + dw * scale;
}

fn remote_proxy_from_json(value: &serde_json::Value, tick: u64) -> Option<RemoteProxy> {
    let object = value.as_object()?;
    let slot = object.get("slot")?.as_u64()?;
    if slot > MAX_REMOTE_PROXIES as u64 {
        return None;
    }
    let position = vec3_from_json(object.get("position")?)?;
    let rotation = quat_from_json(object.get("rotation")?)?;
    let velocity = vec3_from_json(object.get("velocity")?)?;
    let angular_velocity = vec3_from_json(object.get("angular_velocity")?)?;
    let fresh = object.get("fresh")?.as_bool()?;
    Some(RemoteProxy {
        slot: slot as u32,
        position,
        rotation,
        velocity,
        angular_velocity,
        updated_tick: tick,
        fresh,
    })
}

fn vec3_from_json(value: &serde_json::Value) -> Option<Vec3> {
    let array = value.as_array()?;
    if array.len() != 3 {
        return None;
    }
    let mut out = [0.0f32; 3];
    for (index, item) in array.iter().enumerate() {
        let component = item.as_f64()? as f32;
        if !component.is_finite() {
            return None;
        }
        out[index] = component;
    }
    Some(Vec3::from_array(out))
}

fn quat_from_json(value: &serde_json::Value) -> Option<Quat> {
    let array = value.as_array()?;
    if array.len() != 4 {
        return None;
    }
    let mut out = [0.0f32; 4];
    for (index, item) in array.iter().enumerate() {
        let component = item.as_f64()? as f32;
        if !component.is_finite() {
            return None;
        }
        out[index] = component;
    }
    let rotation = Quat::from_xyzw(out[0], out[1], out[2], out[3]);
    if rotation.length_squared() <= 1e-8 {
        return None;
    }
    Some(rotation.normalize())
}

fn race_controls(phase: RacePhase, driving: Controls) -> Controls {
    match phase {
        RacePhase::Free | RacePhase::Running => driving,
        RacePhase::Held => Controls::default(),
    }
}

fn oriented_spawn(tracker: &RaceTracker, base: &SpawnPoint) -> SpawnPoint {
    let mut spawn = base.clone();
    match tracker.grid_spawn(base) {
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

fn race_state_json(tracker: Option<&RaceTracker>) -> String {
    match tracker {
        None => serde_json::json!({ "available": false }).to_string(),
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
            .to_string()
        }
    }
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

fn snapshot_for(vehicle: &Vehicle, last_throttle: f32, last_brake: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; SNAPSHOT_STATE_FLOATS];
    let state_data = &vehicle.state;
    out[state::POSITION..state::POSITION + 3].copy_from_slice(&state_data.position.to_array());
    out[state::ROTATION..state::ROTATION + 4].copy_from_slice(&[
        state_data.rotation.x,
        state_data.rotation.y,
        state_data.rotation.z,
        state_data.rotation.w,
    ]);
    out[state::VELOCITY..state::VELOCITY + 3].copy_from_slice(&state_data.velocity.to_array());
    out[state::ANGULAR_VELOCITY..state::ANGULAR_VELOCITY + 3]
        .copy_from_slice(&state_data.angular_velocity.to_array());

    let mut contact = Vec3::ZERO;
    let mut normal = Vec3::ZERO;
    let mut contact_count = 0.0f32;
    for (index, wheel) in state_data.wheels.iter().enumerate() {
        out[state::WHEEL_ANGULAR_SPEEDS + index] = wheel.angular_velocity;
        out[state::SUSPENSION_TRAVEL + index] = wheel.suspension_compression;
        out[state::SLIP_RATIO + index] = wheel.slip_ratio;
        out[state::SLIP_ANGLE + index] = wheel.slip_angle;
        out[state::TIRE_LOAD + index] = wheel.normal_load;
        out[state::CONTACT_FLAGS + index] = if wheel.contact { 1.0 } else { 0.0 };
        out[state::SURFACE_FRICTION + index] = wheel.surface_friction;
        out[state::WHEEL_STEER_ANGLE + index] = wheel.steer_angle;
        out[state::WHEEL_SPIN_ANGLE + index] = wheel.spin_angle;
        if wheel.contact {
            contact += wheel.contact_point;
            normal += wheel.contact_normal;
            contact_count += 1.0;
        }
    }
    if contact_count > 0.0 {
        contact /= contact_count;
        normal = normal.normalize_or(Vec3::Y);
    } else {
        contact = state_data.position;
        normal = Vec3::Y;
    }
    out[state::CONTACT_CENTER..state::CONTACT_CENTER + 3].copy_from_slice(&contact.to_array());
    out[state::CONTACT_NORMAL..state::CONTACT_NORMAL + 3].copy_from_slice(&normal.to_array());
    out[state::ENGINE_RPM] = state_data.engine_rpm;
    out[state::RACK_TORQUE] = state_data.steering_rack_torque;
    out[state::THROTTLE] = last_throttle;
    out[state::BRAKE] = last_brake;
    out[state::GEAR] = state_data.gear as f32;
    out[state::ABS_ACTIVE] = if vehicle.abs_active() { 1.0 } else { 0.0 };
    out[state::ESC_ACTIVITY] = vehicle.esc_activity();
    out[state::TICK] = state_data.tick as f32;
    let mut surface_ids = 0u32;
    for (index, wheel) in state_data.wheels.iter().enumerate() {
        surface_ids |= ((wheel.surface_id as u32) & 0x3f) << (index * 6);
    }
    out[state::SURFACE_IDS] = surface_ids as f32;
    out
}

/// Number of AI slots to build from the supplied packs.
///
/// Bounded by the pack array length, [`MAX_AI`], and the start-grid slots after
/// the player's. An empty array or a single-slot grid yields zero AI.
fn ai_slot_count(pack_count: usize, available_slots: usize) -> usize {
    pack_count.min(MAX_AI as usize).min(available_slots)
}

/// Effective collision box for a pack manifest.
///
/// An explicit calibrated box is used directly with no extra skin; otherwise
/// legacy packs fall back to the visual AABB plus [`sim_core::COLLISION_SKIN`].
fn collision_box_from_manifest(manifest: &sim_types::AssetManifest) -> CollisionBox {
    if let Some(calibration) = manifest
        .calibration
        .as_ref()
        .and_then(|calibration| calibration.collision_box.as_ref())
    {
        CollisionBox {
            half_width: calibration.half_width,
            half_length: calibration.half_length,
            center_x: calibration.center_x,
            center_z: calibration.center_z,
        }
    } else {
        CollisionBox::from_aabb(&manifest.bounds)
    }
}

/// Parses one car pack into independent physics, collision, and shift setup.
fn car_setup_from_pack(bytes: &[u8]) -> Result<AiCarSetup, JsValue> {
    let pack = sim_asset::Pack::from_bytes(bytes).map_err(js_error)?;
    if pack.kind() != sim_types::AssetKind::Car {
        return Err(JsValue::from_str("expected a car pack"));
    }
    let physics = pack.car_physics_owned().map_err(js_error)?;
    let collision_box = collision_box_from_manifest(pack.manifest());
    let diff_lock = pack.manifest().differential.unwrap_or(0.0);
    Ok(AiCarSetup::from_physics(physics, collision_box, diff_lock))
}

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_types::{
        Aabb, AeroSpec, AssetKind, AssetManifest, AssetStats, BrakeSpec, CarCalibration, ChunkKind,
        CollisionBoxCalibration, DriveLayout, DrivetrainSpec, EngineSpec, EntryPoints, Layout,
        LayoutDirection, PacejkaCoefficients, SectorSpec, StartFinish, SteeringSpec, SurfaceSpec,
        SuspensionSpec, TireSpec, TorquePoint, TrackCollision, TrackMetadata, WheelPhysics,
        ENGINE_FRAME, ENGINE_UNITS, MAGIC, RACE_DATA_VERSION, SCHEMA_VERSION,
    };

    fn physics() -> sim_types::CarPhysics {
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

    fn collider() -> TrackCollider {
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

    fn grid(name: &str, position: [f32; 3]) -> SpawnPoint {
        SpawnPoint {
            name: String::from(name),
            position,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn race() -> RaceData {
        RaceData {
            version: RACE_DATA_VERSION,
            layout: Layout {
                layout_id: String::from("test"),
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
                section_id: String::from("test"),
                fraction: 0.0,
                position: [0.0, 0.0, 0.0],
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            },
            sectors: vec![
                SectorSpec {
                    name: String::from("sector_1"),
                    start_fraction: 0.0,
                    end_fraction: 0.5,
                },
                SectorSpec {
                    name: String::from("sector_2"),
                    start_fraction: 0.5,
                    end_fraction: 1.0,
                },
            ],
        }
    }

    fn default_start_grid() -> Vec<SpawnPoint> {
        vec![
            grid("grid_0", [0.0, 0.0, 2.0]),
            grid("grid_1", [1.0, 0.0, 3.0]),
            grid("grid_2", [2.0, 0.0, 4.0]),
        ]
    }

    fn grid_race() -> RaceData {
        let mut race = race();
        race.layout.points = vec![[0.0, 0.0, 0.0], [200.0, 0.0, 0.0]];
        race.layout.closed = false;
        race.layout.half_width = 10.0;
        race
    }

    fn grid_start() -> Vec<SpawnPoint> {
        vec![
            grid("grid_0", [10.0, 0.0, 3.0]),
            grid("grid_1", [18.0, 0.0, 2.0]),
            grid("grid_2", [26.0, 0.0, 1.0]),
            grid("grid_3", [34.0, 0.0, 0.0]),
        ]
    }

    fn grid_race_with_slots() -> RaceData {
        let mut race = race();
        race.layout.points = vec![[0.0, 0.0, 0.0], [400.0, 0.0, 0.0]];
        race.layout.closed = false;
        race.layout.half_width = 10.0;
        race
    }

    fn grid_start_with_slots(count: usize) -> Vec<SpawnPoint> {
        (0..count)
            .map(|index| {
                grid(
                    &format!("grid_{index}"),
                    [10.0 + 8.0 * index as f32, 0.0, 3.0],
                )
            })
            .collect()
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

    fn simulation() -> Simulation {
        simulation_with_ai(1)
    }

    fn simulation_with_ai(ai_count: usize) -> Simulation {
        let mut start_grid = default_start_grid();
        while start_grid.len() < ai_count + 1 {
            let index = start_grid.len();
            start_grid.push(grid(
                &format!("grid_{index}"),
                [index as f32, 0.0, 2.0 + index as f32],
            ));
        }
        simulation_from_race_with_grid(race(), start_grid, ai_count)
    }

    fn setup_from_physics(physics: sim_types::CarPhysics) -> AiCarSetup {
        let collision_box = CollisionBox::from_car_physics(&physics);
        AiCarSetup::from_physics(physics, collision_box, 0.0)
    }

    fn boxing(half_width: f32, half_length: f32) -> CollisionBox {
        CollisionBox::from_aabb(&Aabb {
            min: [-half_width, 0.0, -half_length],
            max: [half_width, 1.2, half_length],
        })
    }

    fn simulation_from_race_with_grid(
        race: RaceData,
        start_grid: Vec<SpawnPoint>,
        ai_count: usize,
    ) -> Simulation {
        let setups = (0..ai_count)
            .map(|_| setup_from_physics(physics()))
            .collect();
        simulation_from_race_with_setups(race, start_grid, setup_from_physics(physics()), setups)
    }

    fn simulation_from_race_with_setups(
        race: RaceData,
        start_grid: Vec<SpawnPoint>,
        player: AiCarSetup,
        ai_setups: Vec<AiCarSetup>,
    ) -> Simulation {
        let collider = collider();
        let spawn = start_grid
            .first()
            .cloned()
            .unwrap_or_else(|| grid("spawn", [0.0, 0.0, 0.0]));
        let mut vehicle = Vehicle::new(player.physics, collider.clone(), &spawn);
        vehicle.set_collision_box(player.collision_box);
        vehicle.set_default_diff_lock(player.diff_lock);
        let mut ai_cars = Vec::new();
        for (index, setup) in ai_setups.into_iter().enumerate() {
            let Some(ai) = AiCar::new(
                setup,
                collider.clone(),
                &race,
                &start_grid,
                index,
                AiPace::default(),
            ) else {
                break;
            };
            ai_cars.push(ai);
        }
        Simulation {
            vehicle,
            last_throttle: 0.0,
            last_brake: 0.0,
            ai_cars,
            race: Some(race),
            start_grid,
            race_phase: RacePhase::Free,
            race_laps: 0,
            contacts: Vec::new(),
            contact_cooldowns: Vec::new(),
            remote_contact: RemoteContactState::default(),
        }
    }

    fn place_pairs(simulation: &mut Simulation, pairs: &[(usize, Vec3)]) {
        for (slot, position) in pairs {
            if *slot == 0 {
                simulation.vehicle.state.position = *position;
                simulation.vehicle.state.velocity = Vec3::ZERO;
                simulation.vehicle.state.angular_velocity = Vec3::ZERO;
            } else if let Some(ai) = simulation.ai_cars.get_mut(slot - 1) {
                ai.vehicle.state.position = *position;
                ai.vehicle.state.velocity = Vec3::ZERO;
                ai.vehicle.state.angular_velocity = Vec3::ZERO;
            }
        }
    }

    fn contact_events(simulation: &mut Simulation) -> Vec<serde_json::Value> {
        serde_json::from_str(&simulation.drain_contacts()).expect("contact JSON")
    }

    fn force_player_ai_contact(simulation: &mut Simulation) {
        place_pairs(
            simulation,
            &[
                (0, Vec3::new(0.0, 0.25, 0.0)),
                (1, Vec3::new(0.0, 0.25, 3.4)),
            ],
        );
        simulation.vehicle.state.tick += 1;
        if let Some(ai) = simulation.ai_cars.first_mut() {
            ai.vehicle.state.tick = simulation.vehicle.state.tick;
        }
        simulation.resolve_contacts();
    }

    #[test]
    fn ai_race_state_serializes_all_contract_fields() {
        let simulation = simulation();
        let value: serde_json::Value =
            serde_json::from_str(&simulation.ai_race_state(0)).expect("parse ai race state");

        assert_eq!(value["available"], serde_json::json!(true));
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
    fn ai_race_state_invalid_index_is_unavailable() {
        let simulation = simulation();
        let value: serde_json::Value =
            serde_json::from_str(&simulation.ai_race_state(7)).expect("parse ai race state");

        assert_eq!(value, serde_json::json!({ "available": false }));
    }

    #[test]
    fn place_on_race_grid_holds_player_and_ai_until_start() {
        let mut simulation = simulation();
        simulation.place_on_race_grid(0);
        assert_eq!(simulation.race_phase, RacePhase::Held);

        let player_grid = simulation.start_grid[0].position;
        assert!((simulation.vehicle.state.position.x - player_grid[0]).abs() < 0.2);
        assert!((simulation.vehicle.state.position.z - player_grid[2]).abs() < 0.2);

        simulation.step(1.0, 0.0, 0.0, 1, 0.0, 0.0);
        assert_eq!(simulation.last_throttle, 0.0);
        assert_eq!(simulation.ai_cars[0].last_throttle, 0.0);
        assert!(
            simulation.ai_cars[0].vehicle.state.velocity.length() < 0.1,
            "ai moved while held"
        );

        simulation.start_race(3);
        assert_eq!(simulation.race_phase, RacePhase::Running);
        assert_eq!(simulation.race_laps, 3);
        simulation.step(1.0, 0.0, 0.0, 1, 0.0, 0.0);
        assert_eq!(simulation.last_throttle, 1.0);
        assert!(simulation.ai_cars[0].last_throttle > 0.0);
    }

    fn assert_grid_x(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.5,
            "expected x {expected}, got {actual}"
        );
    }

    #[test]
    fn player_slot_three_places_player_last_and_ai_ahead() {
        let mut simulation = simulation_from_race_with_grid(grid_race(), grid_start(), 3);
        simulation.place_on_start_grid(3);
        assert_eq!(simulation.race_phase, RacePhase::Held);

        assert_grid_x(simulation.vehicle.state.position.x, 34.0);
        for (ai, expected) in simulation.ai_cars.iter().zip([10.0, 18.0, 26.0]) {
            assert_grid_x(ai.vehicle.state.position.x, expected);
        }
    }

    #[test]
    fn player_slot_zero_keeps_ai_on_later_grids() {
        let mut simulation = simulation_from_race_with_grid(grid_race(), grid_start(), 3);
        simulation.place_on_race_grid(0);

        assert_grid_x(simulation.vehicle.state.position.x, 10.0);
        for (ai, expected) in simulation.ai_cars.iter().zip([18.0, 26.0, 34.0]) {
            assert_grid_x(ai.vehicle.state.position.x, expected);
        }
    }

    #[test]
    fn max_ai_builds_on_a_ten_slot_grid() {
        assert_eq!(MAX_AI, 9);
        let race = grid_race_with_slots();
        let start_grid = grid_start_with_slots(10);
        let collider = collider();
        for index in 0..MAX_AI as usize {
            let ai = AiCar::new(
                setup_from_physics(physics()),
                collider.clone(),
                &race,
                &start_grid,
                index,
                AiPace::default(),
            );
            assert!(ai.is_some(), "missing AI car at grid index {}", index + 1);
        }
        assert!(
            AiCar::new(
                setup_from_physics(physics()),
                collider.clone(),
                &race,
                &start_grid,
                MAX_AI as usize,
                AiPace::default(),
            )
            .is_none(),
            "built an AI car beyond the ten-slot grid"
        );

        let simulation = simulation_from_race_with_grid(race, start_grid, MAX_AI as usize);
        assert_eq!(simulation.ai_count(), MAX_AI);
    }

    #[test]
    fn player_on_last_grid_fills_ai_on_remaining_slots() {
        let mut simulation = simulation_from_race_with_grid(
            grid_race_with_slots(),
            grid_start_with_slots(10),
            MAX_AI as usize,
        );
        simulation.place_on_start_grid(9);
        assert_eq!(simulation.race_phase, RacePhase::Held);

        assert_grid_x(simulation.vehicle.state.position.x, 82.0);
        assert_eq!(simulation.ai_count(), 9);
        for (index, ai) in simulation.ai_cars.iter().enumerate() {
            assert_grid_x(ai.vehicle.state.position.x, 10.0 + 8.0 * index as f32);
        }
    }

    #[test]
    fn place_on_start_grid_uses_metadata_grid_and_falls_back_when_empty() {
        let mut simulation = simulation_from_race_with_grid(grid_race(), grid_start(), 0);
        simulation.place_on_start_grid(2);
        let spawn = simulation.start_grid[2].position;
        assert!((simulation.vehicle.state.position.x - spawn[0]).abs() < 0.2);
        assert!((simulation.vehicle.state.position.z - spawn[2]).abs() < 0.2);

        let mut fallback = simulation_from_race_with_grid(race(), Vec::new(), 0);
        fallback.place_on_start_grid(0);
        assert!(fallback.vehicle.state.position.x.abs() < 0.2);
        assert!(fallback.vehicle.state.position.z.abs() < 0.2);
        assert_eq!(fallback.race_phase, RacePhase::Free);

        fallback.place_on_start_grid(1);
        assert!((fallback.vehicle.state.position.x - 8.0).abs() < 0.2);
    }

    #[test]
    fn ai_continues_driving_after_the_lap_limit() {
        let mut simulation = simulation();
        simulation.start_race(2);

        let ai = &mut simulation.ai_cars[0];
        ai.tracker.arm_grid_start();
        ai.tracker.update(square_point(0.95), 0);
        ai.tracker.update(square_point(0.05), 1);
        ai.tracker.update(square_point(0.50), 2);
        ai.tracker.update(square_point(0.90), 3);
        ai.tracker.update(square_point(0.05), 4);
        ai.tracker.update(square_point(0.50), 5);
        ai.tracker.update(square_point(0.90), 6);
        ai.tracker.update(square_point(0.05), 7);
        ai.vehicle.state.position = square_point(0.05);

        ai.step(RacePhase::Running);

        assert_eq!(ai.tracker.state().lap, 3);
        assert!(ai.last_throttle > 0.0);
        assert!(ai.last_brake <= 0.01);

        // A further completed lap past the limit keeps advancing the AI.
        ai.tracker.update(square_point(0.50), 8);
        ai.tracker.update(square_point(0.90), 9);
        ai.tracker.update(square_point(0.05), 10);
        ai.vehicle.state.position = square_point(0.05);

        ai.step(RacePhase::Running);

        assert_eq!(ai.tracker.state().lap, 4);
        assert!(ai.last_throttle > 0.0);
    }

    #[test]
    fn ten_lap_race_ai_continues_past_the_limit() {
        let mut simulation = simulation();
        simulation.start_race(10);
        assert_eq!(simulation.race_phase, RacePhase::Running);
        assert_eq!(simulation.race_laps, 10);

        let ai = &mut simulation.ai_cars[0];
        ai.tracker.arm_grid_start();

        // The armed grid-start crossing begins lap 1. Complete ten more laps
        // so the tracker reports lap 11, one past the ten-lap race limit.
        let mut tick = 0;
        for _ in 0..11 {
            for progress in [0.5, 0.9, 0.05] {
                ai.tracker.update(square_point(progress), tick);
                tick += 1;
            }
        }
        assert_eq!(ai.tracker.state().lap, 11);

        ai.vehicle.state.position = square_point(0.05);
        ai.step(RacePhase::Running);

        assert!(
            ai.last_throttle > 0.0,
            "AI stopped driving after the ten-lap limit"
        );
        assert!(ai.last_brake <= 0.01, "AI braked after the ten-lap limit");
    }

    #[test]
    fn running_past_the_lap_limit_keeps_full_driver_controls() {
        let driving = Controls {
            steering: 0.3,
            throttle: 0.7,
            brake: 0.2,
            clutch: 0.1,
            gear: 4,
            handbrake: 0.05,
        };

        assert_eq!(race_controls(RacePhase::Free, driving), driving);
        assert_eq!(race_controls(RacePhase::Running, driving), driving);
        assert_eq!(race_controls(RacePhase::Held, driving), Controls::default());
    }

    #[test]
    fn free_and_running_keep_driver_controls() {
        let driving = Controls {
            throttle: 0.7,
            steering: 0.3,
            gear: 2,
            ..Controls::default()
        };
        assert_eq!(race_controls(RacePhase::Free, driving), driving);
        assert_eq!(race_controls(RacePhase::Running, driving), driving);

        let held = race_controls(RacePhase::Held, driving);
        assert_eq!(held.throttle, 0.0);
        assert_eq!(held.brake, 0.0);
    }

    #[test]
    fn player_to_ai_contact_emits_bounded_event() {
        let mut simulation = simulation_with_ai(1);
        place_pairs(
            &mut simulation,
            &[
                (0, Vec3::new(0.0, 0.25, 0.0)),
                (1, Vec3::new(0.0, 0.25, 3.4)),
            ],
        );
        simulation.vehicle.state.velocity = Vec3::new(0.0, 0.0, 4.0);
        simulation.ai_cars[0].vehicle.state.velocity = Vec3::new(0.0, 0.0, -4.0);

        simulation.resolve_contacts();
        let events = contact_events(&mut simulation);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["a"], 0);
        assert_eq!(events[0]["b"], 1);
        assert!(events[0]["speed"].as_f64().unwrap_or(0.0) > 1.0);
        assert_eq!(events[0]["point"].as_array().map(Vec::len), Some(3));
        assert_eq!(events[0]["normal"].as_array().map(Vec::len), Some(3));
        assert_eq!(simulation.drain_contacts(), "[]");
    }

    #[test]
    fn ai_to_ai_contact_emits_bounded_event() {
        let mut simulation = simulation_with_ai(2);
        place_pairs(
            &mut simulation,
            &[
                (0, Vec3::new(100.0, 0.25, 100.0)),
                (1, Vec3::new(0.0, 0.25, 0.0)),
                (2, Vec3::new(0.0, 0.25, 3.4)),
            ],
        );
        simulation.ai_cars[0].vehicle.state.velocity = Vec3::new(0.0, 0.0, 4.0);
        simulation.ai_cars[1].vehicle.state.velocity = Vec3::new(0.0, 0.0, -4.0);

        simulation.resolve_contacts();
        let events = contact_events(&mut simulation);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["a"], 1);
        assert_eq!(events[0]["b"], 2);
        assert!(events[0]["speed"].as_f64().unwrap_or(0.0) > 1.0);
    }

    #[test]
    fn contact_pass_pairs_player_with_last_ai_slot() {
        let mut simulation = simulation_with_ai(9);
        let mut pairs = vec![
            (0, Vec3::new(0.0, 0.25, 0.0)),
            (9, Vec3::new(0.0, 0.25, 3.4)),
        ];
        for slot in 1..9 {
            pairs.push((slot, Vec3::new(1_000.0 + slot as f32 * 10.0, 0.25, 1_000.0)));
        }
        place_pairs(&mut simulation, &pairs);
        simulation.vehicle.state.rotation = Quat::IDENTITY;
        for ai in &mut simulation.ai_cars {
            ai.vehicle.state.rotation = Quat::IDENTITY;
        }
        simulation.vehicle.state.velocity = Vec3::new(0.0, 0.0, 4.0);
        simulation.ai_cars[8].vehicle.state.velocity = Vec3::new(0.0, 0.0, -4.0);

        simulation.resolve_contacts();
        let events = contact_events(&mut simulation);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["a"], 0);
        assert_eq!(events[0]["b"], 9);
        assert!(events[0]["speed"].as_f64().unwrap_or(0.0) > 1.0);
    }

    #[test]
    fn contact_pass_pairs_last_two_ai_slots() {
        let mut simulation = simulation_with_ai(9);
        let mut pairs = vec![
            (8, Vec3::new(0.0, 0.25, 0.0)),
            (9, Vec3::new(0.0, 0.25, 3.4)),
        ];
        pairs.push((0, Vec3::new(-1_000.0, 0.25, -1_000.0)));
        for slot in 1..8 {
            pairs.push((slot, Vec3::new(1_000.0 + slot as f32 * 10.0, 0.25, 1_000.0)));
        }
        place_pairs(&mut simulation, &pairs);
        simulation.vehicle.state.rotation = Quat::IDENTITY;
        for ai in &mut simulation.ai_cars {
            ai.vehicle.state.rotation = Quat::IDENTITY;
        }
        simulation.ai_cars[7].vehicle.state.velocity = Vec3::new(0.0, 0.0, 4.0);
        simulation.ai_cars[8].vehicle.state.velocity = Vec3::new(0.0, 0.0, -4.0);

        simulation.resolve_contacts();
        let events = contact_events(&mut simulation);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["a"], 8);
        assert_eq!(events[0]["b"], 9);
        assert!(events[0]["speed"].as_f64().unwrap_or(0.0) > 1.0);
    }

    #[test]
    fn contact_events_respect_per_pair_cooldown() {
        let mut simulation = simulation_with_ai(1);
        let mut emitted = 0;
        for tick in 0..=120u64 {
            place_pairs(
                &mut simulation,
                &[
                    (0, Vec3::new(0.0, 0.25, 0.0)),
                    (1, Vec3::new(0.0, 0.25, 3.4)),
                ],
            );
            simulation.vehicle.state.tick = tick;
            simulation.ai_cars[0].vehicle.state.tick = tick;
            simulation.resolve_contacts();
            let events = contact_events(&mut simulation);
            assert!(events.len() <= 1, "more than one event in a tick");
            emitted += events.len();
        }
        assert_eq!(emitted, 3, "expected one event per 50-tick window");
    }

    #[test]
    fn ai_count_zero_emits_no_contact_events() {
        let mut simulation = simulation_with_ai(0);
        simulation.vehicle.state.position = Vec3::new(0.0, 0.25, 0.0);
        simulation.vehicle.state.velocity = Vec3::new(0.0, 0.0, 4.0);

        simulation.resolve_contacts();

        assert!(simulation.contacts.is_empty());
        assert_eq!(simulation.drain_contacts(), "[]");
    }

    #[test]
    fn lifecycle_actions_clear_contact_events_and_cooldowns() {
        let mut simulation = simulation_with_ai(1);

        force_player_ai_contact(&mut simulation);
        assert_eq!(simulation.contacts.len(), 1);
        simulation.reset();
        assert!(simulation.contacts.is_empty());
        assert!(simulation.contact_cooldowns.is_empty());
        assert_eq!(simulation.drain_contacts(), "[]");

        force_player_ai_contact(&mut simulation);
        assert_eq!(simulation.contacts.len(), 1);
        simulation.place_on_grid(0);
        assert!(simulation.contacts.is_empty());
        assert!(simulation.contact_cooldowns.is_empty());

        force_player_ai_contact(&mut simulation);
        assert_eq!(simulation.contacts.len(), 1);
        simulation.place_on_race_grid(0);
        assert!(simulation.contacts.is_empty());
        assert!(simulation.contact_cooldowns.is_empty());

        force_player_ai_contact(&mut simulation);
        assert_eq!(simulation.contacts.len(), 1);
        simulation.start_race(3);
        assert!(simulation.contacts.is_empty());
        assert!(simulation.contact_cooldowns.is_empty());
        assert_eq!(simulation.drain_contacts(), "[]");
    }

    #[test]
    fn ai_slots_use_their_own_physics_gearbox_and_collision_box() {
        let light = setup_from_physics(physics());
        let mut heavy_physics = physics();
        heavy_physics.mass = 2_100.0;
        heavy_physics.drivetrain.gear_ratios = vec![3.1, 1.9, 1.1];
        let heavy = AiCarSetup::from_physics(heavy_physics, boxing(1.4, 2.8), 0.0);

        let simulation = simulation_from_race_with_setups(
            race(),
            default_start_grid(),
            light.clone(),
            vec![light, heavy],
        );

        assert_eq!(simulation.ai_count(), 2);
        assert!((simulation.ai_cars[0].vehicle.mass() - 1_270.0).abs() < 0.1);
        assert!((simulation.ai_cars[1].vehicle.mass() - 2_100.0).abs() < 0.1);
        assert_eq!(simulation.ai_cars[0].vehicle.gear_count(), 6);
        assert_eq!(simulation.ai_cars[1].vehicle.gear_count(), 3);

        let small_box = simulation.ai_cars[0].vehicle.collision_box();
        let large_box = simulation.ai_cars[1].vehicle.collision_box();
        assert!(large_box.half_width > small_box.half_width);
        assert!(large_box.half_length > small_box.half_length);
    }

    fn car_pack_with_calibration(bounds: Aabb, calibration: Option<CarCalibration>) -> Vec<u8> {
        let physics_bytes = sim_asset::archive(&physics()).expect("physics archive");
        let chunks = vec![
            sim_asset::ChunkSpec {
                kind: ChunkKind::Physics,
                bytes: physics_bytes,
            },
            sim_asset::ChunkSpec {
                kind: ChunkKind::Visual,
                bytes: vec![0u8; 8],
            },
        ];
        let manifest = AssetManifest {
            magic: MAGIC,
            schema_version: SCHEMA_VERSION,
            kind: AssetKind::Car,
            category: None,
            differential: None,
            calibration,
            id: String::from("test-car"),
            source_hash: [0; 32],
            units: ENGINE_UNITS,
            frame: ENGINE_FRAME,
            bounds,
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
            stats: AssetStats {
                vertices: 0,
                triangles: 0,
                materials: 0,
                textures: 0,
                draw_calls: 0,
            },
            warnings: Vec::new(),
        };
        sim_asset::write_pack(manifest, chunks).expect("pack writes")
    }

    #[test]
    fn car_pack_calibrated_collision_box_is_used_directly_without_skin() {
        let bounds = Aabb {
            min: [-0.9, 0.0, -2.2],
            max: [0.9, 1.2, 2.4],
        };
        let calibration = CarCalibration {
            cockpit_camera: None,
            bonnet_camera: None,
            dash: None,
            collision_box: Some(CollisionBoxCalibration {
                half_width: 0.77,
                half_length: 2.13,
                center_x: 0.11,
                center_z: -0.07,
            }),
            steering_wheel: None,
        };
        let bytes = car_pack_with_calibration(bounds, Some(calibration));
        let setup = car_setup_from_pack(&bytes).expect("car setup");
        assert_eq!(
            setup.collision_box,
            CollisionBox {
                half_width: 0.77,
                half_length: 2.13,
                center_x: 0.11,
                center_z: -0.07,
            }
        );
    }

    #[test]
    fn car_pack_without_calibration_keeps_aabb_and_skin_fallback() {
        let bounds = Aabb {
            min: [-0.9, 0.0, -2.2],
            max: [0.9, 1.2, 2.4],
        };
        let bytes = car_pack_with_calibration(bounds, None);
        let setup = car_setup_from_pack(&bytes).expect("car setup");
        assert_eq!(setup.collision_box, CollisionBox::from_aabb(&bounds));
        assert!(
            (setup.collision_box.half_width - 0.92).abs() < 1e-6,
            "AABB fallback must include the default skin"
        );
    }

    #[test]
    fn ai_count_clamps_to_pack_array_and_grid() {
        assert_eq!(ai_slot_count(0, 9), 0);
        assert_eq!(ai_slot_count(2, 9), 2);
        assert_eq!(ai_slot_count(20, 9), MAX_AI as usize);
        assert_eq!(ai_slot_count(5, 2), 2);
        assert_eq!(ai_slot_count(20, 20), MAX_AI as usize);
        assert_eq!(ai_slot_count(1, 0), 0);
    }

    #[test]
    fn mixed_size_ai_contact_resolves() {
        let player = setup_from_physics(physics());
        let mut large_physics = physics();
        large_physics.mass = 1_900.0;
        let large = AiCarSetup::from_physics(large_physics, boxing(1.4, 2.8), 0.0);
        let mut simulation =
            simulation_from_race_with_setups(race(), default_start_grid(), player, vec![large]);

        place_pairs(
            &mut simulation,
            &[
                (0, Vec3::new(0.0, 0.25, 0.0)),
                (1, Vec3::new(0.0, 0.25, 4.2)),
            ],
        );
        simulation.vehicle.state.rotation = Quat::IDENTITY;
        simulation.ai_cars[0].vehicle.state.rotation = Quat::IDENTITY;
        simulation.vehicle.state.velocity = Vec3::new(0.0, 0.0, 4.0);
        simulation.ai_cars[0].vehicle.state.velocity = Vec3::new(0.0, 0.0, -4.0);

        simulation.resolve_contacts();
        let events = contact_events(&mut simulation);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["a"], 0);
        assert_eq!(events[0]["b"], 1);
        assert!(events[0]["speed"].as_f64().unwrap_or(0.0) > 1.0);
    }

    #[test]
    fn apply_setup_changes_player_only_not_mixed_ai_base_physics() {
        let player = setup_from_physics(physics());
        let mut ai_physics = physics();
        ai_physics.mass = 2_050.0;
        ai_physics.drivetrain.gear_ratios = vec![3.0, 1.9, 1.3];
        let ai_setup = AiCarSetup::from_physics(ai_physics, boxing(1.3, 2.6), 0.0);
        let mut simulation =
            simulation_from_race_with_setups(race(), default_start_grid(), player, vec![ai_setup]);

        let ai_mass_before = simulation.ai_cars[0].vehicle.mass();
        let ai_setup_before = simulation.ai_cars[0].vehicle.setup();

        let mut tuning = simulation.vehicle.setup();
        tuning.engine.redline_rpm = 9_200.0;
        tuning.drivetrain.gear_ratios = vec![2.8, 1.7, 1.2, 0.95];
        let json = serde_json::to_string(&tuning).expect("serialize setup");
        simulation.apply_setup(&json).expect("apply setup");

        assert_eq!(simulation.vehicle.gear_count(), 4);
        assert!((simulation.vehicle.setup().engine.redline_rpm - 9_200.0).abs() < 0.1);

        assert_eq!(simulation.ai_cars[0].vehicle.mass(), ai_mass_before);
        assert_eq!(simulation.ai_cars[0].vehicle.gear_count(), 3);
        assert_eq!(simulation.ai_cars[0].vehicle.setup(), ai_setup_before);

        simulation.reset_setup();
        assert_eq!(simulation.vehicle.gear_count(), 6);
        assert_eq!(simulation.ai_cars[0].vehicle.mass(), ai_mass_before);
        assert_eq!(simulation.ai_cars[0].vehicle.setup(), ai_setup_before);
    }

    fn proxy_json(slot: u32, position: Vec3, velocity: Vec3, fresh: bool) -> String {
        serde_json::json!([{
            "slot": slot,
            "position": position.to_array(),
            "rotation": [0.0, 0.0, 0.0, 1.0],
            "velocity": velocity.to_array(),
            "angular_velocity": [0.0, 0.0, 0.0],
            "fresh": fresh,
        }])
        .to_string()
    }

    fn stage_overlapping_proxy(
        simulation: &mut Simulation,
        slot: u32,
        velocity: Vec3,
        fresh: bool,
    ) {
        simulation.vehicle.state.position = Vec3::new(0.0, 0.25, 0.0);
        simulation.vehicle.state.velocity = Vec3::ZERO;
        simulation.vehicle.state.angular_velocity = Vec3::ZERO;
        simulation.vehicle.state.rotation = Quat::IDENTITY;
        simulation
            .update_remote_proxies(&proxy_json(
                slot,
                Vec3::new(0.0, 0.25, 3.3),
                velocity,
                fresh,
            ))
            .expect("remote proxies");
    }

    #[test]
    fn remote_proxy_contact_is_inert_in_observe_mode() {
        let mut simulation = simulation_with_ai(0);
        simulation.set_remote_contact_mode("observe");
        simulation.vehicle.state.tick = 100;
        stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.0, 0.0, -5.0), true);

        simulation.resolve_remote_contacts();

        assert!(simulation.vehicle.state.velocity.length() < 1e-4);
        assert!(simulation.contacts.is_empty());
    }

    #[test]
    fn remote_proxy_contact_pushes_only_the_local_car() {
        let mut simulation = simulation_with_ai(0);
        simulation.set_remote_contact_mode("proxy");
        simulation.vehicle.state.tick = 100;
        stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.0, 0.0, -5.0), true);

        simulation.resolve_remote_contacts();

        assert!(
            simulation.vehicle.state.velocity.z < -0.1,
            "local car was not pushed away: {:?}",
            simulation.vehicle.state.velocity
        );
        assert_eq!(simulation.remote_proxy_count(), 1);
        let events = contact_events(&mut simulation);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["a"], 0);
        assert_eq!(events[0]["b"], 2);
    }

    #[test]
    fn stale_or_unfresh_proxies_are_skipped() {
        let mut simulation = simulation_with_ai(0);
        simulation.set_remote_contact_mode("proxy");
        simulation.vehicle.state.tick = 100;
        stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.0, 0.0, -5.0), false);
        simulation.resolve_remote_contacts();
        assert!(simulation.vehicle.state.velocity.length() < 1e-4);

        // A feed that stops without sending fresh=false ages out at 250 ms.
        stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.0, 0.0, -5.0), true);
        simulation.vehicle.state.tick += REMOTE_STALE_TICKS + 1;
        simulation.resolve_remote_contacts();
        assert!(simulation.vehicle.state.velocity.length() < 1e-4);
    }

    #[test]
    fn proxy_impulse_is_capped_and_cools_down() {
        let mut simulation = simulation_with_ai(0);
        simulation.set_remote_contact_mode("proxy");
        simulation.vehicle.state.tick = 100;
        stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.0, 0.0, -80.0), true);

        simulation.resolve_remote_contacts();
        assert!(
            simulation.vehicle.state.velocity.length() <= REMOTE_CONTACT_DV_CAP + 1e-3,
            "impulse exceeded cap: {:?}",
            simulation.vehicle.state.velocity
        );
        let after_first = simulation.vehicle.state.velocity;

        // Same tick: separation may continue, but no second impulse.
        simulation.resolve_remote_contacts();
        assert!(
            (simulation.vehicle.state.velocity - after_first).length() < 1e-4,
            "cooldown did not suppress the second impulse"
        );
    }

    #[test]
    fn proxy_contact_is_deterministic_for_same_inputs() {
        let run = || {
            let mut simulation = simulation_with_ai(0);
            simulation.set_remote_contact_mode("proxy");
            simulation.vehicle.state.tick = 100;
            stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.5, 0.0, -12.0), true);
            simulation.resolve_remote_contacts();
            (
                simulation.vehicle.state.velocity,
                simulation.vehicle.state.angular_velocity,
                contact_events(&mut simulation),
            )
        };

        assert_eq!(run(), run());
    }

    #[test]
    fn removing_a_proxy_drops_its_state() {
        let mut simulation = simulation_with_ai(0);
        simulation.set_remote_contact_mode("proxy");
        simulation.vehicle.state.tick = 100;
        stage_overlapping_proxy(&mut simulation, 1, Vec3::new(0.0, 0.0, -5.0), true);
        simulation.resolve_remote_contacts();
        assert_eq!(simulation.remote_proxy_count(), 1);

        simulation.update_remote_proxies("[]").expect("clear");
        assert_eq!(simulation.remote_proxy_count(), 0);
        assert!(simulation.remote_contact.impulse_cooldowns.is_empty());
    }

    #[test]
    fn simulate_path_emits_contact_events() {
        let mut simulation = simulation_with_ai(1);
        place_pairs(
            &mut simulation,
            &[
                (0, Vec3::new(0.0, 0.25, 0.0)),
                (1, Vec3::new(0.0, 0.25, 3.4)),
            ],
        );
        simulation.vehicle.state.velocity = Vec3::new(0.0, 0.0, 6.0);
        simulation.ai_cars[0].vehicle.state.velocity = Vec3::new(0.0, 0.0, -6.0);

        simulation.simulate(0.02, 0.0, 0.0, 0.0, 1);
        let events = contact_events(&mut simulation);

        assert!(!events.is_empty(), "simulate did not emit a contact");
        assert!(events.iter().all(|event| event["tick"].as_u64().is_some()));
    }
}
