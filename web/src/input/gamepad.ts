export const GAMEPAD_ACTIONS = [
  "steer",
  "throttle",
  "brake",
  "handbrake",
  "clutch",
  "shiftUp",
  "shiftDown",
  "neutral",
  "reverse",
  "camera",
  "reset",
  "pause",
  "ready",
] as const;

export type GamepadAction = (typeof GAMEPAD_ACTIONS)[number];

export const GAMEPAD_ACTION_LABELS: Record<GamepadAction, string> = {
  steer: "Steer",
  throttle: "Throttle",
  brake: "Brake",
  handbrake: "Handbrake",
  clutch: "Clutch",
  shiftUp: "Shift up",
  shiftDown: "Shift down",
  neutral: "Neutral",
  reverse: "Reverse",
  camera: "Camera",
  reset: "Reset car",
  pause: "Pause menu",
  ready: "Ready",
};

export interface GamepadBindingButton {
  kind: "button";
  index: number;
}

export interface GamepadBindingAxis {
  kind: "axis";
  index: number;
  sign: 1 | -1;
}

export type GamepadBinding = GamepadBindingButton | GamepadBindingAxis;
export type GamepadBindings = Record<GamepadAction, GamepadBinding>;
export type GamepadOverrides = Partial<Record<GamepadAction, GamepadBinding>>;

const BUTTON_BINDING_LABELS: Record<number, string> = {
  0: "A",
  1: "B",
  2: "X",
  3: "Y",
  4: "LB",
  5: "RB",
  6: "LT",
  7: "RT",
  8: "Back",
  9: "Start",
  10: "Left Stick",
  11: "Right Stick",
  12: "D-pad Up",
  13: "D-pad Down",
  14: "D-pad Left",
  15: "D-pad Right",
  16: "Guide",
};

const AXIS_BINDING_LABELS: Record<number, string> = {
  0: "Left Stick X",
  1: "Left Stick Y",
  2: "Right Stick X",
  3: "Right Stick Y",
};

export const GAMEPAD_STORAGE_KEY = "lapster.gamepad.v1";
export const GAMEPAD_STEER_DEADZONE = 0.15;
export const GAMEPAD_BUTTON_THRESHOLD = 0.5;

export const DEFAULT_GAMEPAD_BINDINGS: GamepadBindings = {
  steer: { kind: "axis", index: 0, sign: -1 },
  throttle: { kind: "button", index: 7 },
  brake: { kind: "button", index: 6 },
  handbrake: { kind: "button", index: 0 },
  clutch: { kind: "button", index: 1 },
  shiftUp: { kind: "button", index: 5 },
  shiftDown: { kind: "button", index: 4 },
  neutral: { kind: "button", index: 12 },
  reverse: { kind: "button", index: 13 },
  camera: { kind: "button", index: 3 },
  reset: { kind: "button", index: 2 },
  pause: { kind: "button", index: 9 },
  ready: { kind: "button", index: 0 },
};

export function gamepadStorageKey(devChannel: boolean): string {
  return devChannel ? "lapster.gamepad.dev.v1" : GAMEPAD_STORAGE_KEY;
}

function cloneBinding(binding: GamepadBinding): GamepadBinding {
  return binding.kind === "button"
    ? { kind: "button", index: binding.index }
    : { kind: "axis", index: binding.index, sign: binding.sign };
}

export function defaultGamepadBindings(): GamepadBindings {
  const result = {} as GamepadBindings;
  for (const action of GAMEPAD_ACTIONS) {
    result[action] = cloneBinding(DEFAULT_GAMEPAD_BINDINGS[action]);
  }
  return result;
}

export function sanitizeGamepadBinding(value: unknown): GamepadBinding | null {
  if (!value || typeof value !== "object") {
    return null;
  }
  const record = value as Record<string, unknown>;
  const index = Number(record.index);
  if (!Number.isInteger(index) || index < 0 || index > 32) {
    return null;
  }
  if (record.kind === "button") {
    return { kind: "button", index };
  }
  if (record.kind === "axis") {
    if (index > 16) {
      return null;
    }
    if (record.sign !== 1 && record.sign !== -1) {
      return null;
    }
    return { kind: "axis", index, sign: record.sign };
  }
  return null;
}

export function sanitizeGamepadOverrides(value: unknown): GamepadOverrides {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return {};
  }
  const record = value as Record<string, unknown>;
  const result: GamepadOverrides = {};
  for (const action of GAMEPAD_ACTIONS) {
    if (!Object.prototype.hasOwnProperty.call(record, action)) {
      continue;
    }
    const binding = sanitizeGamepadBinding(record[action]);
    if (binding) {
      result[action] = binding;
    }
  }
  return result;
}

export function resolveGamepadBindings(
  overrides: GamepadOverrides | null | undefined,
): GamepadBindings {
  const result = defaultGamepadBindings();
  if (!overrides) {
    return result;
  }
  for (const action of GAMEPAD_ACTIONS) {
    const binding = overrides[action];
    if (binding) {
      result[action] = cloneBinding(binding);
    }
  }
  return result;
}

export interface GamepadProfileStore {
  version: 1;
  devices: Record<string, GamepadOverrides>;
  selectedDeviceId?: string;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function sanitizeGamepadStore(value: unknown): GamepadProfileStore {
  const empty = (): GamepadProfileStore => ({ version: 1, devices: {} });
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return empty();
  }
  const record = value as Record<string, unknown>;
  if (record.version !== 1) {
    return empty();
  }
  if (
    !record.devices ||
    typeof record.devices !== "object" ||
    Array.isArray(record.devices)
  ) {
    return empty();
  }
  const store = empty();
  for (const [deviceId, rawOverrides] of Object.entries(
    record.devices as Record<string, unknown>,
  )) {
    if (typeof deviceId !== "string" || deviceId.length === 0) {
      continue;
    }
    const overrides = sanitizeGamepadOverrides(rawOverrides);
    if (Object.keys(overrides).length > 0) {
      store.devices[deviceId] = overrides;
    }
  }
  if (
    typeof record.selectedDeviceId === "string" &&
    record.selectedDeviceId.length > 0
  ) {
    store.selectedDeviceId = record.selectedDeviceId;
  }
  return store;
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

export function loadGamepadStore(
  storage?: StorageLike | null,
  key: string = GAMEPAD_STORAGE_KEY,
): GamepadProfileStore {
  const target = resolveStorage(storage);
  if (!target) {
    return { version: 1, devices: {} };
  }
  try {
    const raw = target.getItem(key);
    if (!raw) {
      return { version: 1, devices: {} };
    }
    return sanitizeGamepadStore(JSON.parse(raw));
  } catch {
    return { version: 1, devices: {} };
  }
}

export function saveGamepadStore(
  store: GamepadProfileStore,
  storage?: StorageLike | null,
  key: string = GAMEPAD_STORAGE_KEY,
): void {
  const target = resolveStorage(storage);
  if (!target) {
    return;
  }
  try {
    target.setItem(key, JSON.stringify(store));
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

export function loadGamepadBindings(
  deviceId: string,
  storage?: StorageLike | null,
  key: string = GAMEPAD_STORAGE_KEY,
): GamepadBindings {
  const store = loadGamepadStore(storage, key);
  return resolveGamepadBindings(store.devices[deviceId]);
}

export function saveGamepadBinding(
  deviceId: string,
  action: GamepadAction,
  binding: GamepadBinding,
  storage?: StorageLike | null,
  key: string = GAMEPAD_STORAGE_KEY,
): GamepadBindings {
  const store = loadGamepadStore(storage, key);
  const overrides = {
    ...(store.devices[deviceId] ?? {}),
    [action]: cloneBinding(binding),
  };
  store.devices[deviceId] = overrides;
  saveGamepadStore(store, storage, key);
  return resolveGamepadBindings(overrides);
}

export function resetGamepadBindings(
  deviceId: string,
  storage?: StorageLike | null,
  key: string = GAMEPAD_STORAGE_KEY,
): GamepadBindings {
  const store = loadGamepadStore(storage, key);
  if (Object.prototype.hasOwnProperty.call(store.devices, deviceId)) {
    delete store.devices[deviceId];
    saveGamepadStore(store, storage, key);
  }
  return defaultGamepadBindings();
}

export function formatGamepadBinding(binding: GamepadBinding): string {
  if (binding.kind === "button") {
    return BUTTON_BINDING_LABELS[binding.index] ?? `Button ${binding.index}`;
  }
  return AXIS_BINDING_LABELS[binding.index] ?? `Axis ${binding.index}`;
}

export function applyGamepadDeadzone(
  value: number,
  deadzone: number = GAMEPAD_STEER_DEADZONE,
): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  const clamped = Math.max(-1, Math.min(1, value));
  const zone = Number.isFinite(deadzone)
    ? Math.max(0, Math.min(0.95, deadzone))
    : GAMEPAD_STEER_DEADZONE;
  const magnitude = Math.abs(clamped);
  if (magnitude <= zone) {
    return 0;
  }
  const rescaled = (magnitude - zone) / (1 - zone);
  return Math.sign(clamped) * Math.max(0, Math.min(1, rescaled));
}

export interface GamepadButtonLike {
  pressed?: boolean;
  value?: number;
}

export interface GamepadPadLike {
  id: string;
  index?: number;
  connected?: boolean;
  mapping?: string;
  axes?: ArrayLike<number>;
  buttons?: ArrayLike<GamepadButtonLike | number | null | undefined>;
}

export function gamepadButtonValue(pad: GamepadPadLike, index: number): number {
  const button = pad.buttons?.[index];
  if (typeof button === "number") {
    return Number.isFinite(button) ? Math.max(0, Math.min(1, button)) : 0;
  }
  if (!button || typeof button !== "object") {
    return 0;
  }
  const value = Number(button.value);
  if (Number.isFinite(value)) {
    return Math.max(0, Math.min(1, value));
  }
  return button.pressed ? 1 : 0;
}

export function gamepadAxisValue(pad: GamepadPadLike, index: number): number {
  const value = Number(pad.axes?.[index]);
  return Number.isFinite(value) ? Math.max(-1, Math.min(1, value)) : 0;
}

export function readGamepadBindingValue(
  pad: GamepadPadLike,
  binding: GamepadBinding,
): number {
  if (binding.kind === "button") {
    return gamepadButtonValue(pad, binding.index);
  }
  return Math.max(
    -1,
    Math.min(1, gamepadAxisValue(pad, binding.index) * binding.sign),
  );
}

function readPositiveAction(
  pad: GamepadPadLike,
  binding: GamepadBinding,
): number {
  if (binding.kind === "button") {
    return gamepadButtonValue(pad, binding.index);
  }
  return Math.max(0, Math.min(1, readGamepadBindingValue(pad, binding)));
}

export interface GamepadSample {
  connected: boolean;
  steer: number;
  throttle: number;
  brake: number;
  handbrake: number;
  clutch: number;
  shiftUp: boolean;
  shiftDown: boolean;
  neutral: boolean;
  reverse: boolean;
  camera: boolean;
  reset: boolean;
  pause: boolean;
  ready: boolean;
}

export function emptyGamepadSample(): GamepadSample {
  return {
    connected: false,
    steer: 0,
    throttle: 0,
    brake: 0,
    handbrake: 0,
    clutch: 0,
    shiftUp: false,
    shiftDown: false,
    neutral: false,
    reverse: false,
    camera: false,
    reset: false,
    pause: false,
    ready: false,
  };
}

const EDGE_ACTIONS = [
  "shiftUp",
  "shiftDown",
  "neutral",
  "reverse",
  "camera",
  "reset",
  "pause",
  "ready",
] as const;

type EdgeAction = (typeof EDGE_ACTIONS)[number];

/**
 * Samples one polled gamepad snapshot into driving values and one-frame action
 * edges. Calling sample() every frame (including while inputs are ignored)
 * keeps edge state current so a held button does not re-fire on resume.
 */
export class GamepadSampler {
  private readonly previous = new Map<EdgeAction, boolean>();

  reset(): void {
    this.previous.clear();
  }

  sample(
    pad: GamepadPadLike | null,
    bindings: GamepadBindings,
    deadzone: number = GAMEPAD_STEER_DEADZONE,
  ): GamepadSample {
    const output = emptyGamepadSample();
    if (!pad) {
      this.previous.clear();
      return output;
    }
    output.connected = true;
    output.steer = applyGamepadDeadzone(
      readGamepadBindingValue(pad, bindings.steer),
      deadzone,
    );
    output.throttle = readPositiveAction(pad, bindings.throttle);
    output.brake = readPositiveAction(pad, bindings.brake);
    output.handbrake = readPositiveAction(pad, bindings.handbrake);
    output.clutch = readPositiveAction(pad, bindings.clutch);
    for (const action of EDGE_ACTIONS) {
      const pressed =
        readGamepadBindingValue(pad, bindings[action]) >
        GAMEPAD_BUTTON_THRESHOLD;
      const wasPressed = this.previous.get(action) === true;
      if (pressed && !wasPressed) {
        output[action] = true;
      }
      this.previous.set(action, pressed);
    }
    return output;
  }
}

export interface GamepadDeviceInfo {
  id: string;
  index: number;
  mapping: string;
}

export interface GamepadDeviceState {
  connected: boolean;
  id: string;
  name: string;
  index: number;
  devices: GamepadDeviceInfo[];
  selectedDeviceId: string | null;
  bindings: GamepadBindings;
  hasOverrides: boolean;
  capture: GamepadAction | null;
}

export interface GamepadManagerOptions {
  storage?: StorageLike | null;
  storageKey?: string;
  steeringDeadzone?: number;
  getGamepads?: () => ArrayLike<GamepadPadLike | null>;
}

export interface GamepadManagerPoll {
  state: GamepadDeviceState;
  sample: GamepadSample;
  captured: boolean;
}

const CAPTURE_AXIS_THRESHOLD = 0.5;

function defaultGetGamepads(): ArrayLike<GamepadPadLike | null> {
  try {
    if (
      typeof navigator !== "undefined" &&
      typeof navigator.getGamepads === "function"
    ) {
      return navigator.getGamepads() as unknown as ArrayLike<GamepadPadLike | null>;
    }
  } catch {
    // Some embedded contexts throw when the Gamepad API is blocked.
  }
  return [];
}

export interface GamepadPadEntry {
  pad: GamepadPadLike;
  arrayIndex: number;
  browserIndex: number;
}

function normaliseBrowserIndex(
  pad: GamepadPadLike,
  fallback: number,
): number {
  if (
    typeof pad.index === "number" &&
    Number.isFinite(pad.index) &&
    pad.index >= 0
  ) {
    return Math.trunc(pad.index);
  }
  return fallback;
}

/**
 * Filters `navigator.getGamepads()` output down to live entries and records
 * both the array slot and the browser's gamepad index (which can differ from
 * the slot when entries are sparse or reordered).
 */
export function listConnectedGamepads(
  pads: ArrayLike<GamepadPadLike | null | undefined>,
): GamepadPadEntry[] {
  const entries: GamepadPadEntry[] = [];
  for (let index = 0; index < pads.length; index += 1) {
    const pad = pads[index];
    if (!pad || pad.connected === false) {
      continue;
    }
    entries.push({
      pad,
      arrayIndex: index,
      browserIndex: normaliseBrowserIndex(pad, index),
    });
  }
  entries.sort(
    (a, b) =>
      a.browserIndex - b.browserIndex || a.arrayIndex - b.arrayIndex,
  );
  return entries;
}

/**
 * Scores how likely a gamepad entry is to be a real controller. Standard
 * mapped pads dominate; otherwise pads with axes and more buttons beat
 * button-only/no-input devices such as USB speakers exposed by Chrome.
 */
export function gamepadScore(pad: GamepadPadLike): number {
  const axes = pad.axes?.length ?? 0;
  const buttons = pad.buttons?.length ?? 0;
  if (pad.mapping === "standard") {
    return 10000 + Math.min(axes, 32) * 10 + Math.min(buttons, 64);
  }
  if (axes > 0) {
    return 1000 + Math.min(axes, 16) * 20 + Math.min(buttons, 64);
  }
  if (buttons > 0) {
    return 100 + Math.min(buttons, 16);
  }
  return 0;
}

export function pickBestGamepad(
  entries: GamepadPadEntry[],
  options: {
    preferId?: string | null;
    currentId?: string | null;
    currentIndex?: number | null;
  } = {},
): GamepadPadEntry | null {
  if (entries.length === 0) {
    return null;
  }
  let pool = entries;
  if (options.preferId) {
    const matches = entries.filter(
      (entry) => entry.pad.id === options.preferId,
    );
    if (matches.length > 0) {
      pool = matches;
    }
  }
  const isCurrent = (entry: GamepadPadEntry) =>
    Boolean(
      options.currentId &&
        entry.pad.id === options.currentId &&
        (options.currentIndex === undefined ||
          options.currentIndex === null ||
          entry.browserIndex === options.currentIndex),
    );
  const sorted = [...pool].sort((a, b) => {
    const scoreDiff = gamepadScore(b.pad) - gamepadScore(a.pad);
    if (scoreDiff !== 0) {
      return scoreDiff;
    }
    const currentDiff = Number(isCurrent(b)) - Number(isCurrent(a));
    if (currentDiff !== 0) {
      return currentDiff;
    }
    return (
      a.browserIndex - b.browserIndex || a.arrayIndex - b.arrayIndex
    );
  });
  return sorted[0] ?? null;
}

function gamepadDevicesFromEntries(
  entries: GamepadPadEntry[],
): GamepadDeviceInfo[] {
  return entries.map((entry) => ({
    id: entry.pad.id,
    index: entry.browserIndex,
    mapping: entry.pad.mapping ?? "",
  }));
}

function gamepadDevicesEqual(
  a: GamepadDeviceInfo[],
  b: GamepadDeviceInfo[],
): boolean {
  if (a.length !== b.length) {
    return false;
  }
  for (let index = 0; index < a.length; index += 1) {
    const left = a[index];
    const right = b[index];
    if (
      left.id !== right.id ||
      left.index !== right.index ||
      left.mapping !== right.mapping
    ) {
      return false;
    }
  }
  return true;
}

/** Best connected real gamepad across the browser's current device list. */
export function preferredGamepad(
  pads: ArrayLike<GamepadPadLike | null | undefined> = defaultGetGamepads(),
): GamepadPadLike | null {
  return pickBestGamepad(listConnectedGamepads(pads))?.pad ?? null;
}

export function firstStandardGamepad(): GamepadPadLike | null {
  const entries = listConnectedGamepads(defaultGetGamepads()).filter(
    (entry) => entry.pad.mapping === "standard",
  );
  return pickBestGamepad(entries)?.pad ?? null;
}

function captureAxisSign(
  action: GamepadAction,
  rawValue: number,
): 1 | -1 {
  // Standard stick axes are positive to the right. Steering is positive to the
  // left (matching the keyboard), so steer keeps the inverted sign. Other axis
  // actions use the direction of the captured motion as their positive side.
  if (action === "steer") {
    return -1;
  }
  return rawValue < 0 ? -1 : 1;
}

export class GamepadManager {
  private readonly storage?: StorageLike | null;
  private readonly storageKey: string;
  private readonly steeringDeadzone: number;
  private readonly getGamepads: () => ArrayLike<GamepadPadLike | null>;
  private readonly listeners = new Set<(state: GamepadDeviceState) => void>();
  private readonly sampler = new GamepadSampler();
  private store: GamepadProfileStore;
  private bindings: GamepadBindings = defaultGamepadBindings();
  private activeId: string | null = null;
  private activeName = "";
  private activeIndex: number | null = null;
  private activeArrayIndex: number | null = null;
  private activeConnected = false;
  private devices: GamepadDeviceInfo[] = [];
  private selectedDeviceId: string | null = null;
  private hasOverrides = false;
  private captureAction: GamepadAction | null = null;
  private capturePrevButtons: boolean[] | null = null;
  private capturePrevAxes: boolean[] | null = null;
  private readonly onConnectionChange: () => void;

  constructor(options: GamepadManagerOptions = {}) {
    this.storage = options.storage;
    this.storageKey = options.storageKey ?? GAMEPAD_STORAGE_KEY;
    this.steeringDeadzone =
      options.steeringDeadzone ?? GAMEPAD_STEER_DEADZONE;
    this.getGamepads = options.getGamepads ?? defaultGetGamepads;
    this.store = loadGamepadStore(this.storage, this.storageKey);
    this.selectedDeviceId = this.store.selectedDeviceId ?? null;
    this.onConnectionChange = () => {
      this.updateActive(this.readPads());
    };
    if (
      typeof window !== "undefined" &&
      typeof window.addEventListener === "function"
    ) {
      window.addEventListener("gamepadconnected", this.onConnectionChange);
      window.addEventListener("gamepaddisconnected", this.onConnectionChange);
    }
    this.updateActive(this.readPads());
  }

  destroy(): void {
    if (
      typeof window !== "undefined" &&
      typeof window.removeEventListener === "function"
    ) {
      window.removeEventListener("gamepadconnected", this.onConnectionChange);
      window.removeEventListener("gamepaddisconnected", this.onConnectionChange);
    }
    this.listeners.clear();
    this.captureAction = null;
    this.capturePrevButtons = null;
    this.capturePrevAxes = null;
  }

  subscribe(listener: (state: GamepadDeviceState) => void): () => void {
    this.listeners.add(listener);
    listener(this.getState());
    return () => {
      this.listeners.delete(listener);
    };
  }

  private readPads(): Array<GamepadPadLike | null> {
    try {
      const raw = this.getGamepads();
      return Array.from(raw);
    } catch {
      return [];
    }
  }

  private updateActive(pads: Array<GamepadPadLike | null>): {
    pad: GamepadPadLike | null;
    changed: boolean;
  } {
    const entries = listConnectedGamepads(pads);
    const nextDevices = gamepadDevicesFromEntries(entries);
    const devicesChanged = !gamepadDevicesEqual(nextDevices, this.devices);
    const selected = pickBestGamepad(entries, {
      preferId: this.selectedDeviceId,
      currentId: this.activeId,
      currentIndex: this.activeIndex,
    });
    const active = selected?.pad ?? null;
    const nextId = active?.id ?? null;
    const nextConnected = nextId !== null;
    const nextIndex = nextConnected ? selected!.browserIndex : null;
    const nextArrayIndex = nextConnected ? selected!.arrayIndex : null;
    const activeChanged =
      nextId !== this.activeId ||
      nextIndex !== this.activeIndex ||
      nextArrayIndex !== this.activeArrayIndex ||
      nextConnected !== this.activeConnected;
    if (activeChanged) {
      this.activeId = nextId;
      this.activeName = active?.id ?? "";
      this.activeIndex = nextIndex;
      this.activeArrayIndex = nextArrayIndex;
      this.activeConnected = nextConnected;
      this.capturePrevButtons = null;
      this.capturePrevAxes = null;
      this.sampler.reset();
      if (nextId !== null) {
        this.loadDeviceBindings(nextId);
      } else {
        this.bindings = defaultGamepadBindings();
        this.hasOverrides = false;
      }
    }
    if (devicesChanged) {
      this.devices = nextDevices;
    }
    const changed = activeChanged || devicesChanged;
    if (changed) {
      this.notify();
    }
    return { pad: active, changed };
  }

  private locateActivePad(pads: Array<GamepadPadLike | null>): GamepadPadLike | null {
    if (this.activeId === null) {
      return null;
    }
    const entries = listConnectedGamepads(pads);
    const exact = entries.find(
      (entry) =>
        entry.pad.id === this.activeId &&
        (this.activeIndex === null || entry.browserIndex === this.activeIndex),
    );
    if (exact) {
      return exact.pad;
    }
    return entries.find((entry) => entry.pad.id === this.activeId)?.pad ?? null;
  }

  selectDevice(id: string | null): void {
    const nextId = typeof id === "string" && id.length > 0 ? id : null;
    this.store = loadGamepadStore(this.storage, this.storageKey);
    if (nextId === null) {
      delete this.store.selectedDeviceId;
    } else {
      this.store.selectedDeviceId = nextId;
    }
    saveGamepadStore(this.store, this.storage, this.storageKey);
    this.selectedDeviceId = nextId;
    const result = this.updateActive(this.readPads());
    if (!result.changed) {
      this.notify();
    }
  }

  private loadDeviceBindings(deviceId: string): void {
    this.store = loadGamepadStore(this.storage, this.storageKey);
    const overrides = this.store.devices[deviceId] ?? {};
    this.bindings = resolveGamepadBindings(overrides);
    this.hasOverrides = Object.keys(overrides).length > 0;
  }

  private notify(): void {
    const state = this.getState();
    for (const listener of [...this.listeners]) {
      try {
        listener(state);
      } catch (error) {
        console.warn("gamepad listener failed", error);
      }
    }
  }

  refresh(): GamepadDeviceState {
    this.updateActive(this.readPads());
    return this.getState();
  }

  getState(): GamepadDeviceState {
    const bindings = {} as GamepadBindings;
    for (const action of GAMEPAD_ACTIONS) {
      bindings[action] = cloneBinding(this.bindings[action]);
    }
    return {
      connected: this.activeConnected,
      id: this.activeId ?? "",
      name: this.activeName,
      index: this.activeIndex ?? -1,
      devices: this.devices.map((device) => ({ ...device })),
      selectedDeviceId: this.selectedDeviceId,
      bindings,
      hasOverrides: this.hasOverrides,
      capture: this.captureAction,
    };
  }

  isCaptureActive(): boolean {
    return this.captureAction !== null;
  }

  startCapture(action: GamepadAction): void {
    this.captureAction = action;
    this.capturePrevButtons = null;
    this.capturePrevAxes = null;
    const active = this.locateActivePad(this.readPads());
    if (active) {
      this.captureBaseline(active);
    }
    this.notify();
  }

  cancelCapture(): void {
    if (this.captureAction === null) {
      return;
    }
    this.captureAction = null;
    this.capturePrevButtons = null;
    this.capturePrevAxes = null;
    this.notify();
  }

  resetActiveToAuto(): void {
    this.captureAction = null;
    this.capturePrevButtons = null;
    this.capturePrevAxes = null;
    if (this.activeId !== null) {
      this.store = loadGamepadStore(this.storage, this.storageKey);
      if (
        Object.prototype.hasOwnProperty.call(this.store.devices, this.activeId)
      ) {
        delete this.store.devices[this.activeId];
        saveGamepadStore(this.store, this.storage, this.storageKey);
      }
      this.bindings = defaultGamepadBindings();
      this.hasOverrides = false;
    }
    this.notify();
  }

  setBinding(action: GamepadAction, binding: GamepadBinding): void {
    if (this.activeId === null) {
      return;
    }
    this.store = loadGamepadStore(this.storage, this.storageKey);
    const nextOverrides: GamepadOverrides = {
      ...(this.store.devices[this.activeId] ?? {}),
      [action]: cloneBinding(binding),
    };
    this.store.devices[this.activeId] = nextOverrides;
    saveGamepadStore(this.store, this.storage, this.storageKey);
    this.bindings = resolveGamepadBindings(nextOverrides);
    this.hasOverrides = Object.keys(nextOverrides).length > 0;
    this.notify();
  }

  private captureBaseline(pad: GamepadPadLike): void {
    const buttons = pad.buttons ?? [];
    const axes = pad.axes ?? [];
    this.capturePrevButtons = [];
    for (let index = 0; index < buttons.length; index += 1) {
      this.capturePrevButtons.push(
        gamepadButtonValue(pad, index) > GAMEPAD_BUTTON_THRESHOLD,
      );
    }
    this.capturePrevAxes = [];
    for (let index = 0; index < axes.length; index += 1) {
      this.capturePrevAxes.push(
        Math.abs(gamepadAxisValue(pad, index)) >= CAPTURE_AXIS_THRESHOLD,
      );
    }
  }

  private pollCapture(pad: GamepadPadLike): boolean {
    const action = this.captureAction;
    if (action === null) {
      return false;
    }
    if (this.capturePrevButtons === null || this.capturePrevAxes === null) {
      this.captureBaseline(pad);
      return false;
    }
    const buttonCount = pad.buttons?.length ?? 0;
    for (let index = 0; index < buttonCount; index += 1) {
      const pressed =
        gamepadButtonValue(pad, index) > GAMEPAD_BUTTON_THRESHOLD;
      const wasPressed = this.capturePrevButtons[index] === true;
      this.capturePrevButtons[index] = pressed;
      if (pressed && !wasPressed) {
        this.completeCapture(action, { kind: "button", index });
        return true;
      }
    }
    const axisCount = pad.axes?.length ?? 0;
    for (let index = 0; index < axisCount; index += 1) {
      const raw = gamepadAxisValue(pad, index);
      const active = Math.abs(raw) >= CAPTURE_AXIS_THRESHOLD;
      const wasActive = this.capturePrevAxes[index] === true;
      this.capturePrevAxes[index] = active;
      if (active && !wasActive) {
        this.completeCapture(action, {
          kind: "axis",
          index,
          sign: captureAxisSign(action, raw),
        });
        return true;
      }
    }
    return false;
  }

  private completeCapture(
    action: GamepadAction,
    binding: GamepadBinding,
  ): void {
    this.captureAction = null;
    this.capturePrevButtons = null;
    this.capturePrevAxes = null;
    if (this.activeId === null) {
      this.notify();
      return;
    }
    this.store = loadGamepadStore(this.storage, this.storageKey);
    const nextOverrides: GamepadOverrides = {
      ...(this.store.devices[this.activeId] ?? {}),
      [action]: cloneBinding(binding),
    };
    this.store.devices[this.activeId] = nextOverrides;
    saveGamepadStore(this.store, this.storage, this.storageKey);
    this.bindings = resolveGamepadBindings(nextOverrides);
    this.hasOverrides = Object.keys(nextOverrides).length > 0;
    this.notify();
  }

  poll(): GamepadManagerPoll {
    const pads = this.readPads();
    const { pad: active } = this.updateActive(pads);
    if (!active) {
      const sample = this.sampler.sample(null, this.bindings, this.steeringDeadzone);
      return { state: this.getState(), sample, captured: false };
    }
    const sample = this.sampler.sample(
      active,
      this.bindings,
      this.steeringDeadzone,
    );
    let captured = false;
    if (this.captureAction !== null) {
      captured = this.pollCapture(active);
    }
    return { state: this.getState(), sample, captured };
  }
}
