use core::fmt;

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize as SerdeDeserialize, Serialize as SerdeSerialize};

pub const MAGIC: [u8; 4] = *b"LSIM";
pub const SCHEMA_VERSION: u16 = 4;
pub const PACK_FORMAT_VERSION: u16 = 1;
pub const PACK_HEADER_SIZE: usize = 64;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackHeader {
    pub magic: [u8; 4],
    pub format_version: u16,
    pub header_size: u16,
    pub manifest_offset: u64,
    pub manifest_len: u64,
    pub pack_len: u64,
    pub reserved: [u8; 32],
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum AssetKind {
    Car,
    Track,
}

impl AssetKind {
    pub fn required_entrypoints(self) -> &'static [ChunkKind] {
        static CAR_REQUIRED: [ChunkKind; 2] = [ChunkKind::Physics, ChunkKind::Visual];
        static TRACK_REQUIRED: [ChunkKind; 3] =
            [ChunkKind::Visual, ChunkKind::Collision, ChunkKind::Metadata];
        match self {
            AssetKind::Car => &CAR_REQUIRED,
            AssetKind::Track => &TRACK_REQUIRED,
        }
    }
}

/// Product category for a car asset.
///
/// Categories exist so a race or room can be restricted to one class while
/// still allowing any car from that class. Track assets and legacy car packs
/// may omit the category in the manifest.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
#[serde(rename_all = "lowercase")]
pub enum CarCategory {
    Road,
    Gp67,
    Drift,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum ChunkKind {
    Physics,
    Visual,
    Collision,
    Metadata,
    Audio,
    Texture,
    Race,
}

impl ChunkKind {
    pub const ALL: [ChunkKind; 7] = [
        ChunkKind::Physics,
        ChunkKind::Visual,
        ChunkKind::Collision,
        ChunkKind::Metadata,
        ChunkKind::Audio,
        ChunkKind::Texture,
        ChunkKind::Race,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ChunkKind::Physics => "physics",
            ChunkKind::Visual => "visual",
            ChunkKind::Collision => "collision",
            ChunkKind::Metadata => "metadata",
            ChunkKind::Audio => "audio",
            ChunkKind::Texture => "texture",
            ChunkKind::Race => "race",
        }
    }
}

impl fmt::Display for ChunkKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum Compression {
    None,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum Handedness {
    Right,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum Axis {
    X,
    Y,
    Z,
    NegX,
    NegY,
    NegZ,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum LengthUnit {
    Meter,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum MassUnit {
    Kilogram,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum TimeUnit {
    Second,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum AngleUnit {
    Radian,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct UnitSystem {
    pub length: LengthUnit,
    pub mass: MassUnit,
    pub time: TimeUnit,
    pub angle: AngleUnit,
}

pub const ENGINE_UNITS: UnitSystem = UnitSystem {
    length: LengthUnit::Meter,
    mass: MassUnit::Kilogram,
    time: TimeUnit::Second,
    angle: AngleUnit::Radian,
};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct Frame {
    pub handedness: Handedness,
    pub up: Axis,
    pub forward: Axis,
}

pub const ENGINE_FRAME: Frame = Frame {
    handedness: Handedness::Right,
    up: Axis::Y,
    forward: Axis::NegZ,
};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct Aabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Aabb {
    pub fn is_valid(&self) -> bool {
        self.min
            .iter()
            .zip(self.max.iter())
            .all(|(min, max)| min.is_finite() && max.is_finite() && min <= max)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct ChunkRef {
    pub kind: ChunkKind,
    pub offset: u64,
    pub len: u64,
    pub align: u32,
    pub hash: [u8; 32],
    pub compression: Compression,
    pub schema_version: u16,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct EntryPoints {
    pub physics: Option<u32>,
    pub visual: Option<u32>,
    pub collision: Option<u32>,
    pub metadata: Option<u32>,
    pub audio: Option<u32>,
    pub texture: Option<u32>,
    #[serde(default)]
    pub race: Option<u32>,
}

impl EntryPoints {
    pub fn get(&self, kind: ChunkKind) -> Option<u32> {
        match kind {
            ChunkKind::Physics => self.physics,
            ChunkKind::Visual => self.visual,
            ChunkKind::Collision => self.collision,
            ChunkKind::Metadata => self.metadata,
            ChunkKind::Audio => self.audio,
            ChunkKind::Texture => self.texture,
            ChunkKind::Race => self.race,
        }
    }

    pub fn entries(&self) -> [(ChunkKind, Option<u32>); 7] {
        [
            (ChunkKind::Physics, self.physics),
            (ChunkKind::Visual, self.visual),
            (ChunkKind::Collision, self.collision),
            (ChunkKind::Metadata, self.metadata),
            (ChunkKind::Audio, self.audio),
            (ChunkKind::Texture, self.texture),
            (ChunkKind::Race, self.race),
        ]
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct AssetStats {
    pub vertices: u32,
    pub triangles: u32,
    pub materials: u16,
    pub textures: u16,
    pub draw_calls: u16,
}

/// Per-car visual calibration overrides. Optional fields fall back to the
/// renderer and collision heuristics when omitted.
#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct CarCalibration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cockpit_camera: Option<CameraShotCalibration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bonnet_camera: Option<CameraShotCalibration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<DashCalibration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision_box: Option<CollisionBoxCalibration>,
    /// Car-local placement of the shared cockpit steering wheel mesh.
    ///
    /// Every car pack baked by the asset compiler embeds the shared steering
    /// wheel mesh. This optional additive field positions it per car; absent
    /// values fall back to the pack visual's steering wheel transform.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steering_wheel: Option<SteeringWheelCalibration>,
}

/// Car-local camera shot in metres with a vertical FOV in radians.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct CameraShotCalibration {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub fov_y: f32,
}

/// Car-local cockpit dial translations for the three synthetic gauges.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct DashCalibration {
    pub speed: [f32; 3],
    pub rpm: [f32; 3],
    pub gear: [f32; 3],
}

/// Planar XZ collision box override in car-local metres. The effective box is
/// these extents and centre directly, without adding the default skin.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct CollisionBoxCalibration {
    pub half_width: f32,
    pub half_length: f32,
    pub center_x: f32,
    pub center_z: f32,
}

/// Car-local steering wheel placement.
///
/// `position` is the wheel centre in car-local metres. `rotation_deg` is the
/// car-local orientation in degrees, applied X then Y then Z (`Rz * Ry * Rx`);
/// the shared wheel model faces +Z with the wheel plane in local XY. `scale`
/// is a uniform factor and defaults to `1.0` when omitted.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct SteeringWheelCalibration {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_steering_wheel_scale")]
    pub scale: f32,
}

fn default_steering_wheel_scale() -> f32 {
    1.0
}

impl CarCalibration {
    pub fn is_valid(&self) -> bool {
        fn finite3(value: &[f32; 3]) -> bool {
            value.iter().all(|component| component.is_finite())
        }
        fn shot_valid(shot: &CameraShotCalibration) -> bool {
            finite3(&shot.eye)
                && finite3(&shot.target)
                && shot.fov_y.is_finite()
                && shot.fov_y > 0.0
        }
        fn box_valid(calibration: &CollisionBoxCalibration) -> bool {
            calibration.half_width.is_finite()
                && calibration.half_width > 0.0
                && calibration.half_length.is_finite()
                && calibration.half_length > 0.0
                && calibration.center_x.is_finite()
                && calibration.center_z.is_finite()
        }
        let cameras_valid = self.cockpit_camera.as_ref().is_none_or(shot_valid)
            && self.bonnet_camera.as_ref().is_none_or(shot_valid);
        let dash_valid = self
            .dash
            .as_ref()
            .is_none_or(|dash| finite3(&dash.speed) && finite3(&dash.rpm) && finite3(&dash.gear));
        let box_ok = self.collision_box.as_ref().is_none_or(box_valid);
        let steering_valid = self.steering_wheel.as_ref().is_none_or(|steering| {
            finite3(&steering.position)
                && finite3(&steering.rotation_deg)
                && steering.scale.is_finite()
                && steering.scale > 0.0
        });
        cameras_valid && dash_valid && box_ok && steering_valid
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct AssetManifest {
    pub magic: [u8; 4],
    pub schema_version: u16,
    pub kind: AssetKind,
    /// Optional product category. Cars should set this; tracks and legacy
    /// packs may omit it. The field is additive JSON metadata, so
    /// `SCHEMA_VERSION` does not change and old packs stay readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<CarCategory>,
    /// Optional differential lock setup hint for car packs.
    ///
    /// `0.0` is an open differential and `1.0` is fully locked. The field is
    /// additive JSON metadata, so old packs default to an open differential
    /// and `SCHEMA_VERSION` does not change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differential: Option<f32>,
    /// Optional per-car visual calibration (cameras, dial offsets, collision
    /// box). Additive JSON metadata; omitted on legacy packs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration: Option<CarCalibration>,
    pub id: String,
    pub source_hash: [u8; 32],
    pub units: UnitSystem,
    pub frame: Frame,
    pub bounds: Aabb,
    pub chunks: Vec<ChunkRef>,
    pub entrypoints: EntryPoints,
    pub stats: AssetStats,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManifestError {
    BadMagic,
    UnsupportedVersion(u16),
    EmptyId,
    EmptyChunks,
    InvalidBounds,
    InvalidCalibration,
    InvalidAlignment {
        index: u32,
        align: u32,
    },
    MisalignedChunk {
        index: u32,
        offset: u64,
        align: u32,
    },
    EmptyChunk(u32),
    UnsupportedChunkVersion {
        index: u32,
        version: u16,
    },
    InvalidEntryPoint {
        kind: ChunkKind,
        index: u32,
    },
    WrongEntryPointKind {
        expected: ChunkKind,
        index: u32,
        actual: ChunkKind,
    },
    MissingEntryPoint(ChunkKind),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::BadMagic => f.write_str("asset magic does not match LSIM"),
            ManifestError::UnsupportedVersion(version) => {
                write!(f, "unsupported manifest version {version}")
            }
            ManifestError::EmptyId => f.write_str("asset id is empty"),
            ManifestError::EmptyChunks => f.write_str("manifest has no chunks"),
            ManifestError::InvalidBounds => f.write_str("asset bounds are invalid"),
            ManifestError::InvalidCalibration => f.write_str("asset calibration is invalid"),
            ManifestError::InvalidAlignment { index, align } => {
                write!(f, "chunk {index} has invalid alignment {align}")
            }
            ManifestError::MisalignedChunk {
                index,
                offset,
                align,
            } => write!(f, "chunk {index} offset {offset} is not aligned to {align}"),
            ManifestError::EmptyChunk(index) => write!(f, "chunk {index} is empty"),
            ManifestError::UnsupportedChunkVersion { index, version } => {
                write!(f, "chunk {index} has unsupported version {version}")
            }
            ManifestError::InvalidEntryPoint { kind, index } => {
                write!(f, "entrypoint {kind} references missing chunk {index}")
            }
            ManifestError::WrongEntryPointKind {
                expected,
                index,
                actual,
            } => write!(
                f,
                "entrypoint {expected} references chunk {index} of kind {actual}"
            ),
            ManifestError::MissingEntryPoint(kind) => {
                write!(f, "required entrypoint {kind} is missing")
            }
        }
    }
}

impl std::error::Error for ManifestError {}

impl AssetManifest {
    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.magic != MAGIC {
            return Err(ManifestError::BadMagic);
        }
        if self.schema_version != SCHEMA_VERSION {
            return Err(ManifestError::UnsupportedVersion(self.schema_version));
        }
        if self.id.is_empty() {
            return Err(ManifestError::EmptyId);
        }
        if !self.bounds.is_valid() {
            return Err(ManifestError::InvalidBounds);
        }
        if self
            .calibration
            .as_ref()
            .is_some_and(|calibration| !calibration.is_valid())
        {
            return Err(ManifestError::InvalidCalibration);
        }
        if self.chunks.is_empty() {
            return Err(ManifestError::EmptyChunks);
        }

        for (index, chunk) in self.chunks.iter().enumerate() {
            let index = index as u32;
            if !chunk.align.is_power_of_two() {
                return Err(ManifestError::InvalidAlignment {
                    index,
                    align: chunk.align,
                });
            }
            if chunk.offset % u64::from(chunk.align) != 0 {
                return Err(ManifestError::MisalignedChunk {
                    index,
                    offset: chunk.offset,
                    align: chunk.align,
                });
            }
            if chunk.len == 0 {
                return Err(ManifestError::EmptyChunk(index));
            }
            if chunk.schema_version != SCHEMA_VERSION {
                return Err(ManifestError::UnsupportedChunkVersion {
                    index,
                    version: chunk.schema_version,
                });
            }
        }

        for (kind, entry) in self.entrypoints.entries() {
            let Some(index) = entry else {
                continue;
            };
            let Some(chunk) = self.chunks.get(index as usize) else {
                return Err(ManifestError::InvalidEntryPoint { kind, index });
            };
            if chunk.kind != kind {
                return Err(ManifestError::WrongEntryPointKind {
                    expected: kind,
                    index,
                    actual: chunk.kind,
                });
            }
        }

        for kind in self.kind.required_entrypoints() {
            if self.entrypoints.get(*kind).is_none() {
                return Err(ManifestError::MissingEntryPoint(*kind));
            }
        }

        Ok(())
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct PacejkaCoefficients {
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct TireSpec {
    pub lateral: PacejkaCoefficients,
    pub longitudinal: PacejkaCoefficients,
    pub relaxation_length: f32,
    pub peak_slip_ratio: f32,
    pub peak_slip_angle: f32,
    pub friction_scale: f32,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct SuspensionSpec {
    pub travel: f32,
    pub spring_rate: f32,
    pub damper_bump: f32,
    pub damper_rebound: f32,
    pub anti_roll: f32,
    pub ride_height: f32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct WheelPhysics {
    pub name: String,
    pub is_front: bool,
    pub is_left: bool,
    pub position: [f32; 3],
    pub radius: f32,
    pub width: f32,
    pub steerable: bool,
    pub driven: bool,
    pub suspension: SuspensionSpec,
    pub tire: TireSpec,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct TorquePoint {
    pub rpm: f32,
    pub torque_nm: f32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct EngineSpec {
    pub idle_rpm: f32,
    pub redline_rpm: f32,
    pub torque_curve: Vec<TorquePoint>,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub enum DriveLayout {
    Front,
    Rear,
    All,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct DrivetrainSpec {
    pub gear_ratios: Vec<f32>,
    pub final_drive: f32,
    pub clutch_max_torque: f32,
    pub drive_layout: DriveLayout,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct BrakeSpec {
    pub max_torque: [f32; 4],
    pub bias: f32,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct SteeringSpec {
    pub max_angle: f32,
    pub ratio: f32,
    pub caster: f32,
    pub kingpin_inclination: f32,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct AeroSpec {
    pub drag_coefficient: f32,
    pub frontal_area: f32,
    pub downforce_coefficient: f32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct CarPhysics {
    pub mass: f32,
    pub inertia: [f32; 3],
    pub center_of_gravity: [f32; 3],
    pub wheelbase: f32,
    pub track_width: [f32; 2],
    pub wheels: [WheelPhysics; 4],
    pub engine: EngineSpec,
    pub drivetrain: DrivetrainSpec,
    pub brakes: BrakeSpec,
    pub steering: SteeringSpec,
    pub aero: AeroSpec,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct NodeTransform {
    pub translation: [f32; 3],
    pub rotation_xyzw: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct MeshRef {
    pub name: String,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub index_offset: u32,
    pub index_count: u32,
    pub material: u16,
    pub bounds: Aabb,
    pub lod: u8,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct MaterialRef {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_texture: Option<u32>,
    #[serde(default)]
    pub outline: bool,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct TextureRef {
    pub name: String,
    pub mime: String,
    pub hash: [u8; 32],
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct MeshBuffers {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct WheelVisual {
    pub name: String,
    pub mesh: u32,
    pub transform: NodeTransform,
    pub radius: f32,
    pub width: f32,
    pub is_front: bool,
    pub is_left: bool,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct CarVisual {
    pub meshes: Vec<MeshRef>,
    pub materials: Vec<MaterialRef>,
    pub textures: Vec<TextureRef>,
    pub mesh_buffers: Vec<MeshBuffers>,
    pub body: NodeTransform,
    pub wheels: [WheelVisual; 4],
    pub steering_wheel: Option<NodeTransform>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct SpawnPoint {
    pub name: String,
    pub position: [f32; 3],
    pub rotation_xyzw: [f32; 4],
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct CameraSpec {
    pub name: String,
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub fov_y: f32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct SectorSpec {
    pub name: String,
    pub start_fraction: f32,
    pub end_fraction: f32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct SurfaceSpec {
    pub id: u16,
    pub name: String,
    pub friction: f32,
    pub roughness: f32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct TrackMetadata {
    pub name: String,
    pub length: f32,
    pub spawns: Vec<SpawnPoint>,
    /// Pole-first start grid used by free drive and race. Empty falls back to
    /// the first spawn (and then the garage-bay layout).
    pub start_grid: Vec<SpawnPoint>,
    pub pit_boxes: Vec<SpawnPoint>,
    pub cameras: Vec<CameraSpec>,
    pub sectors: Vec<SectorSpec>,
    pub surfaces: Vec<SurfaceSpec>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct TrackCollision {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub surface_ids: Vec<u16>,
    pub bounds: Aabb,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct InstanceRef {
    pub mesh: u32,
    pub transform: NodeTransform,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[archive(check_bytes)]
pub struct TrackVisual {
    pub meshes: Vec<MeshRef>,
    pub materials: Vec<MaterialRef>,
    pub textures: Vec<TextureRef>,
    pub mesh_buffers: Vec<MeshBuffers>,
    pub instances: Vec<InstanceRef>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn pack_header_layout_is_stable() {
        assert_eq!(size_of::<PackHeader>(), PACK_HEADER_SIZE);
        assert_eq!(align_of::<PackHeader>(), 8);
        assert_eq!(offset_of!(PackHeader, magic), 0);
        assert_eq!(offset_of!(PackHeader, format_version), 4);
        assert_eq!(offset_of!(PackHeader, header_size), 6);
        assert_eq!(offset_of!(PackHeader, manifest_offset), 8);
        assert_eq!(offset_of!(PackHeader, manifest_len), 16);
        assert_eq!(offset_of!(PackHeader, pack_len), 24);
        assert_eq!(offset_of!(PackHeader, reserved), 32);
    }

    fn manifest(kind: AssetKind, entrypoints: EntryPoints) -> AssetManifest {
        AssetManifest {
            magic: MAGIC,
            schema_version: SCHEMA_VERSION,
            kind,
            category: None,
            differential: None,
            calibration: None,
            id: String::from("test"),
            source_hash: [0; 32],
            units: ENGINE_UNITS,
            frame: ENGINE_FRAME,
            bounds: Aabb {
                min: [-1.0, 0.0, -1.0],
                max: [1.0, 1.0, 1.0],
            },
            chunks: vec![
                ChunkRef {
                    kind: ChunkKind::Physics,
                    offset: 0,
                    len: 32,
                    align: 16,
                    hash: [0; 32],
                    compression: Compression::None,
                    schema_version: SCHEMA_VERSION,
                },
                ChunkRef {
                    kind: ChunkKind::Visual,
                    offset: 32,
                    len: 32,
                    align: 16,
                    hash: [0; 32],
                    compression: Compression::None,
                    schema_version: SCHEMA_VERSION,
                },
                ChunkRef {
                    kind: ChunkKind::Collision,
                    offset: 64,
                    len: 32,
                    align: 16,
                    hash: [0; 32],
                    compression: Compression::None,
                    schema_version: SCHEMA_VERSION,
                },
                ChunkRef {
                    kind: ChunkKind::Metadata,
                    offset: 96,
                    len: 32,
                    align: 16,
                    hash: [0; 32],
                    compression: Compression::None,
                    schema_version: SCHEMA_VERSION,
                },
            ],
            entrypoints,
            stats: AssetStats {
                vertices: 8,
                triangles: 12,
                materials: 1,
                textures: 0,
                draw_calls: 1,
            },
            warnings: Vec::new(),
        }
    }

    #[test]
    fn accepts_valid_car_manifest() {
        let mut manifest = manifest(
            AssetKind::Car,
            EntryPoints {
                physics: Some(0),
                visual: Some(1),
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        assert_eq!(manifest.validate(), Ok(()));
        manifest.magic = *b"NOPE";
        assert_eq!(manifest.validate(), Err(ManifestError::BadMagic));
    }

    #[test]
    fn car_category_serializes_lowercase() {
        assert_eq!(
            serde_json::to_value(CarCategory::Road).expect("road category"),
            serde_json::json!("road")
        );
        assert_eq!(
            serde_json::to_value(CarCategory::Gp67).expect("gp67 category"),
            serde_json::json!("gp67")
        );
        assert_eq!(
            serde_json::to_value(CarCategory::Drift).expect("drift category"),
            serde_json::json!("drift")
        );
        let decoded: CarCategory =
            serde_json::from_value(serde_json::json!("gp67")).expect("decode gp67");
        assert_eq!(decoded, CarCategory::Gp67);
        let drift: CarCategory =
            serde_json::from_value(serde_json::json!("drift")).expect("decode drift");
        assert_eq!(drift, CarCategory::Drift);
    }

    #[test]
    fn manifest_differential_is_optional_and_round_trips() {
        let mut manifest = manifest(
            AssetKind::Car,
            EntryPoints {
                physics: Some(0),
                visual: Some(1),
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        let value = serde_json::to_value(&manifest).expect("serialize manifest");
        assert!(
            !value
                .as_object()
                .expect("manifest object")
                .contains_key("differential"),
            "an absent differential must be omitted from the manifest JSON"
        );

        manifest.differential = Some(0.75);
        let value = serde_json::to_value(&manifest).expect("serialize manifest");
        assert_eq!(value.get("differential"), Some(&serde_json::json!(0.75)));
        let decoded: AssetManifest = serde_json::from_value(value).expect("decode manifest");
        assert_eq!(decoded.differential, Some(0.75));
    }

    #[test]
    fn manifest_calibration_is_optional_and_round_trips() {
        let mut manifest = manifest(
            AssetKind::Car,
            EntryPoints {
                physics: Some(0),
                visual: Some(1),
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        let value = serde_json::to_value(&manifest).expect("serialize manifest");
        assert!(
            !value
                .as_object()
                .expect("manifest object")
                .contains_key("calibration"),
            "absent calibration must be omitted from the manifest JSON"
        );

        let calibration = CarCalibration {
            cockpit_camera: Some(CameraShotCalibration {
                eye: [0.1, 1.2, 0.3],
                target: [0.1, 1.1, -20.0],
                fov_y: 1.0,
            }),
            bonnet_camera: Some(CameraShotCalibration {
                eye: [0.0, 1.0, -0.5],
                target: [0.0, 0.9, -20.0],
                fov_y: 1.0,
            }),
            dash: Some(DashCalibration {
                speed: [0.1, 0.2, 0.3],
                rpm: [0.0, -0.05, -0.01],
                gear: [0.0, 0.0, 0.0],
            }),
            collision_box: Some(CollisionBoxCalibration {
                half_width: 0.9,
                half_length: 2.1,
                center_x: 0.0,
                center_z: 0.1,
            }),
            steering_wheel: Some(SteeringWheelCalibration {
                position: [-0.35, 0.82, -0.18],
                rotation_deg: [0.0, 90.0, 0.0],
                scale: 1.0,
            }),
        };
        manifest.calibration = Some(calibration.clone());
        let value = serde_json::to_value(&manifest).expect("serialize manifest");
        let decoded: AssetManifest =
            serde_json::from_value(value).expect("decode calibrated manifest");
        assert_eq!(decoded.calibration, Some(calibration));
        assert_eq!(decoded.validate(), Ok(()));

        let mut invalid = manifest.clone();
        invalid
            .calibration
            .as_mut()
            .expect("calibration")
            .collision_box
            .as_mut()
            .expect("collision box")
            .half_width = 0.0;
        assert_eq!(invalid.validate(), Err(ManifestError::InvalidCalibration));

        let mut invalid_steering = manifest.clone();
        invalid_steering
            .calibration
            .as_mut()
            .expect("calibration")
            .steering_wheel
            .as_mut()
            .expect("steering wheel")
            .scale = 0.0;
        assert_eq!(
            invalid_steering.validate(),
            Err(ManifestError::InvalidCalibration)
        );

        let mut json_value =
            serde_json::to_value(manifest.calibration.as_ref().expect("calibration"))
                .expect("serialize calibration");
        let steering = json_value
            .get_mut("steering_wheel")
            .expect("steering wheel json")
            .as_object_mut()
            .expect("steering wheel object");
        assert!(steering.contains_key("rotation_deg"));
        steering.remove("scale");
        let defaulted: CarCalibration =
            serde_json::from_value(json_value).expect("decode default steering scale");
        assert_eq!(defaulted.steering_wheel.expect("steering wheel").scale, 1.0);
    }

    #[test]
    fn manifest_category_is_optional_for_legacy_packs() {
        let manifest = manifest(
            AssetKind::Car,
            EntryPoints {
                physics: Some(0),
                visual: Some(1),
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        let value = serde_json::to_value(&manifest).expect("serialize manifest");
        let object = value.as_object().expect("manifest object");
        assert!(
            !object.contains_key("category"),
            "an absent category must be omitted from the manifest JSON"
        );
        let decoded: AssetManifest = serde_json::from_value(value).expect("decode legacy manifest");
        assert_eq!(decoded.category, None);
    }

    #[test]
    fn requires_track_entrypoints() {
        let track = manifest(
            AssetKind::Track,
            EntryPoints {
                physics: None,
                visual: Some(1),
                collision: Some(2),
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        assert_eq!(
            track.validate(),
            Err(ManifestError::MissingEntryPoint(ChunkKind::Metadata))
        );
    }

    #[test]
    fn rejects_wrong_entrypoint_kind() {
        let car = manifest(
            AssetKind::Car,
            EntryPoints {
                physics: Some(1),
                visual: Some(1),
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        assert_eq!(
            car.validate(),
            Err(ManifestError::WrongEntryPointKind {
                expected: ChunkKind::Physics,
                index: 1,
                actual: ChunkKind::Visual,
            })
        );
    }

    #[test]
    fn rejects_misaligned_chunk() {
        let mut car = manifest(
            AssetKind::Car,
            EntryPoints {
                physics: Some(0),
                visual: Some(1),
                collision: None,
                metadata: None,
                audio: None,
                texture: None,
                race: None,
            },
        );
        car.chunks[0].offset = 3;
        assert_eq!(
            car.validate(),
            Err(ManifestError::MisalignedChunk {
                index: 0,
                offset: 3,
                align: 16,
            })
        );
    }
}
