export type AssetKind = "Car" | "Track";

export type CarCategory = "road" | "gp67" | "drift";

export type ChunkKind =
  | "Physics"
  | "Visual"
  | "Collision"
  | "Metadata"
  | "Audio"
  | "Texture"
  | "Race";

export type Compression = "None";

export interface UnitSystem {
  length: "Meter";
  mass: "Kilogram";
  time: "Second";
  angle: "Radian";
}

export interface Frame {
  handedness: "Right";
  up: "Y";
  forward: "NegZ";
}

export interface Aabb {
  min: [number, number, number];
  max: [number, number, number];
}

export interface ChunkRef {
  kind: ChunkKind;
  offset: number;
  len: number;
  align: number;
  hash: number[];
  compression: Compression;
  schema_version: number;
}

export interface EntryPoints {
  physics: number | null;
  visual: number | null;
  collision: number | null;
  metadata: number | null;
  audio: number | null;
  texture: number | null;
  race?: number | null;
}

export interface AssetStats {
  vertices: number;
  triangles: number;
  materials: number;
  textures: number;
  draw_calls: number;
}

export interface CameraShotCalibration {
  eye: [number, number, number];
  target: [number, number, number];
  fov_y: number;
}

export interface DashCalibration {
  speed: [number, number, number];
  rpm: [number, number, number];
  gear: [number, number, number];
}

export interface CollisionBoxCalibration {
  half_width: number;
  half_length: number;
  center_x: number;
  center_z: number;
}

/**
 * Car-local steering wheel placement.
 * `position` is the wheel centre in metres; `rotation_deg` is XYZ euler
 * orientation in degrees (applied X then Y then Z, Rz * Ry * Rx); the shared
 * wheel model faces +Z with its plane in local XY. `scale` is uniform and
 * defaults to 1.0 when omitted.
 */
export interface SteeringWheelCalibration {
  position: [number, number, number];
  rotation_deg: [number, number, number];
  scale?: number;
}

/** Optional per-car visual calibration overrides baked into the manifest. */
export interface CarCalibration {
  cockpit_camera?: CameraShotCalibration;
  bonnet_camera?: CameraShotCalibration;
  dash?: DashCalibration;
  collision_box?: CollisionBoxCalibration;
  steering_wheel?: SteeringWheelCalibration;
}

export interface AssetManifest {
  magic: number[];
  schema_version: number;
  kind: AssetKind;
  category?: CarCategory;
  /** Differential lock: 0 open, 1 fully locked. */
  differential?: number;
  /** Optional per-car visual calibration overrides. */
  calibration?: CarCalibration;
  id: string;
  source_hash: number[];
  units: UnitSystem;
  frame: Frame;
  bounds: Aabb;
  chunks: ChunkRef[];
  entrypoints: EntryPoints;
  stats: AssetStats;
  warnings: string[];
}

export interface PackHeader {
  formatVersion: number;
  headerSize: number;
  manifestOffset: number;
  manifestLen: number;
  packLen: number;
}

export interface LoadedPack {
  header: PackHeader;
  manifest: AssetManifest;
  bytes: Uint8Array;
  chunkBytes(kind: ChunkKind): Uint8Array;
}
