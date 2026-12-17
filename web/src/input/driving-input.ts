export const DRIVING_INPUT_PREFERENCES = [
  "auto",
  "wheel",
  "gamepad",
  "keyboard",
] as const;

export type DrivingInputPreference = (typeof DRIVING_INPUT_PREFERENCES)[number];
export type DrivingInputSource = "wheel" | "gamepad" | "keyboard";

export const DEFAULT_DRIVING_INPUT_PREFERENCE: DrivingInputPreference = "auto";
export const DRIVING_INPUT_STORAGE_KEY = "lapster.driving-input.v1";
export const DRIVING_INPUT_STORE_VERSION = 1;

export interface DrivingInputAvailability {
  wheelHasSteering: boolean;
  gamepadConnected: boolean;
}

export interface DrivingInputStore {
  version: 1;
  preference: DrivingInputPreference;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function drivingInputStorageKey(devChannel: boolean): string {
  return devChannel
    ? "lapster.driving-input.dev.v1"
    : DRIVING_INPUT_STORAGE_KEY;
}

export function isDrivingInputPreference(
  value: unknown,
): value is DrivingInputPreference {
  return (
    typeof value === "string" &&
    (DRIVING_INPUT_PREFERENCES as readonly string[]).includes(value)
  );
}

export function sanitizeDrivingInputPreference(
  value: unknown,
): DrivingInputPreference {
  if (isDrivingInputPreference(value)) {
    return value;
  }
  if (value && typeof value === "object" && !Array.isArray(value)) {
    return sanitizeDrivingInputStore(value).preference;
  }
  return DEFAULT_DRIVING_INPUT_PREFERENCE;
}

export function emptyDrivingInputStore(): DrivingInputStore {
  return {
    version: DRIVING_INPUT_STORE_VERSION,
    preference: DEFAULT_DRIVING_INPUT_PREFERENCE,
  };
}

export function sanitizeDrivingInputStore(value: unknown): DrivingInputStore {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return emptyDrivingInputStore();
  }
  const record = value as Record<string, unknown>;
  if (record.version !== DRIVING_INPUT_STORE_VERSION) {
    return emptyDrivingInputStore();
  }
  return {
    version: DRIVING_INPUT_STORE_VERSION,
    preference: isDrivingInputPreference(record.preference)
      ? record.preference
      : DEFAULT_DRIVING_INPUT_PREFERENCE,
  };
}

export function resolveDrivingInput(
  preference: DrivingInputPreference,
  availability: DrivingInputAvailability,
): DrivingInputSource {
  const wheelAvailable = availability.wheelHasSteering === true;
  const gamepadAvailable = availability.gamepadConnected === true;
  const sanitized = sanitizeDrivingInputPreference(preference);
  if (sanitized === "wheel") {
    return wheelAvailable ? "wheel" : "keyboard";
  }
  if (sanitized === "gamepad") {
    return gamepadAvailable ? "gamepad" : "keyboard";
  }
  if (sanitized === "keyboard") {
    return "keyboard";
  }
  if (wheelAvailable) {
    return "wheel";
  }
  if (gamepadAvailable) {
    return "gamepad";
  }
  return "keyboard";
}

export function drivingInputSourceLabel(source: DrivingInputSource): string {
  if (source === "wheel") return "Wheel";
  if (source === "gamepad") return "Gamepad";
  return "Keyboard";
}

export function drivingInputStatusText(
  preference: DrivingInputPreference,
  availability: DrivingInputAvailability,
): string {
  const sanitized = sanitizeDrivingInputPreference(preference);
  const active = resolveDrivingInput(sanitized, availability);
  if (sanitized === "wheel" && active !== "wheel") {
    return "Wheel unavailable — using keyboard";
  }
  if (sanitized === "gamepad" && active !== "gamepad") {
    return "Gamepad unavailable — using keyboard";
  }
  return `Active: ${drivingInputSourceLabel(active)}`;
}

function resolveStorage(storage?: StorageLike | null): StorageLike | null {
  if (storage === null) {
    return null;
  }
  if (storage !== undefined) {
    return storage;
  }
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export function loadDrivingInputPreference(
  storage?: StorageLike | null,
  key: string = DRIVING_INPUT_STORAGE_KEY,
): DrivingInputPreference {
  const target = resolveStorage(storage);
  if (!target) {
    return DEFAULT_DRIVING_INPUT_PREFERENCE;
  }
  try {
    const raw = target.getItem(key);
    if (!raw) {
      return DEFAULT_DRIVING_INPUT_PREFERENCE;
    }
    return sanitizeDrivingInputStore(JSON.parse(raw)).preference;
  } catch {
    return DEFAULT_DRIVING_INPUT_PREFERENCE;
  }
}

export function saveDrivingInputPreference(
  preference: DrivingInputPreference,
  storage?: StorageLike | null,
  key: string = DRIVING_INPUT_STORAGE_KEY,
): void {
  const target = resolveStorage(storage);
  if (!target) {
    return;
  }
  const store: DrivingInputStore = {
    version: DRIVING_INPUT_STORE_VERSION,
    preference: sanitizeDrivingInputPreference(preference),
  };
  try {
    target.setItem(key, JSON.stringify(store));
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}
