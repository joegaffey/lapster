import test from "node:test";
import assert from "node:assert/strict";

import {
  DEFAULT_GAMEPAD_BINDINGS,
  GAMEPAD_ACTIONS,
  GAMEPAD_STORAGE_KEY,
  GamepadManager,
  GamepadSampler,
  applyGamepadDeadzone,
  defaultGamepadBindings,
  formatGamepadBinding,
  gamepadStorageKey,
  loadGamepadBindings,
  loadGamepadStore,
  resetGamepadBindings,
  resolveGamepadBindings,
  sanitizeGamepadBinding,
  sanitizeGamepadStore,
  saveGamepadBinding,
  type GamepadPadLike,
  type StorageLike,
} from "../src/input/gamepad.ts";

function makePad(
  id = "Fake Standard Gamepad",
  options: {
    index?: number;
    mapping?: string;
    axes?: number[];
    buttons?: number;
    connected?: boolean;
  } = {},
): GamepadPadLike & {
  buttons: Array<{ pressed: boolean; value: number }>;
  axes: number[];
} {
  return {
    id,
    index: options.index ?? 0,
    connected: options.connected ?? true,
    mapping: options.mapping ?? "standard",
    axes: options.axes ?? [0, 0, 0, 0],
    buttons: Array.from({ length: options.buttons ?? 17 }, () => ({
      pressed: false,
      value: 0,
    })),
  };
}

function setButton(
  pad: ReturnType<typeof makePad>,
  index: number,
  value: number,
): void {
  pad.buttons[index] = { pressed: value > 0.5, value };
}

function memoryStorage(): StorageLike & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    data,
    getItem(key) {
      return data.has(key) ? data.get(key)! : null;
    },
    setItem(key, value) {
      data.set(key, value);
    },
    removeItem(key) {
      data.delete(key);
    },
  };
}

test("gamepad defaults match the standard Xbox layout", () => {
  assert.deepEqual(defaultGamepadBindings(), {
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
  });
  assert.deepEqual(defaultGamepadBindings(), DEFAULT_GAMEPAD_BINDINGS);
  assert.deepEqual([...GAMEPAD_ACTIONS].sort(), [
    "brake",
    "camera",
    "clutch",
    "handbrake",
    "neutral",
    "pause",
    "ready",
    "reset",
    "reverse",
    "shiftDown",
    "shiftUp",
    "steer",
    "throttle",
  ]);
  assert.equal(formatGamepadBinding(DEFAULT_GAMEPAD_BINDINGS.throttle), "RT");
  assert.equal(formatGamepadBinding(DEFAULT_GAMEPAD_BINDINGS.steer), "Left Stick X");
  assert.equal(gamepadStorageKey(false), GAMEPAD_STORAGE_KEY);
  assert.equal(gamepadStorageKey(true), "lapster.gamepad.dev.v1");
});

test("steering deadzone rescales outside the zone and supports both signs", () => {
  assert.equal(applyGamepadDeadzone(0), 0);
  assert.equal(applyGamepadDeadzone(0.15), 0);
  assert.equal(applyGamepadDeadzone(-0.15), 0);
  assert.ok(Math.abs(applyGamepadDeadzone(0.5) - (0.5 - 0.15) / 0.85) < 1e-9);
  assert.ok(
    Math.abs(applyGamepadDeadzone(-0.5) - -(0.5 - 0.15) / 0.85) < 1e-9,
  );
  assert.equal(applyGamepadDeadzone(4), 1);
  assert.equal(applyGamepadDeadzone(-4), -1);
  assert.equal(applyGamepadDeadzone(Number.NaN), 0);
});

test("sampler reads analog controls and inverts the steering axis", () => {
  const pad = makePad();
  const sampler = new GamepadSampler();
  const bindings = defaultGamepadBindings();

  pad.axes[0] = -1;
  setButton(pad, 7, 0.6);
  setButton(pad, 6, 0.25);
  setButton(pad, 0, 1);
  setButton(pad, 1, 0.4);
  const sample = sampler.sample(pad, bindings);
  assert.equal(sample.connected, true);
  assert.ok(sample.steer > 0.99);
  assert.ok(Math.abs(sample.throttle - 0.6) < 1e-9);
  assert.ok(Math.abs(sample.brake - 0.25) < 1e-9);
  assert.equal(sample.handbrake, 1);
  assert.ok(Math.abs(sample.clutch - 0.4) < 1e-9);

  pad.axes[0] = 0.5;
  const right = sampler.sample(pad, bindings);
  assert.ok(Math.abs(right.steer - -(0.5 - 0.15) / 0.85) < 1e-9);

  pad.axes[0] = 0.1;
  const inside = sampler.sample(pad, bindings);
  assert.equal(inside.steer, 0);
});

test("digital actions fire on press edges only", () => {
  const pad = makePad();
  const sampler = new GamepadSampler();
  const bindings = defaultGamepadBindings();

  setButton(pad, 5, 1);
  setButton(pad, 3, 1);
  let sample = sampler.sample(pad, bindings);
  assert.equal(sample.shiftUp, true);
  assert.equal(sample.camera, true);
  assert.equal(sample.shiftDown, false);

  sample = sampler.sample(pad, bindings);
  assert.equal(sample.shiftUp, false);
  assert.equal(sample.camera, false);

  setButton(pad, 5, 0);
  sample = sampler.sample(pad, bindings);
  assert.equal(sample.shiftUp, false);
  setButton(pad, 5, 1);
  sample = sampler.sample(pad, bindings);
  assert.equal(sample.shiftUp, true);

  setButton(pad, 9, 1);
  sample = sampler.sample(pad, bindings);
  assert.equal(sample.pause, true);
  sample = sampler.sample(pad, bindings);
  assert.equal(sample.pause, false);

  setButton(pad, 12, 1);
  setButton(pad, 13, 1);
  setButton(pad, 2, 1);
  setButton(pad, 4, 1);
  setButton(pad, 0, 1);
  sample = sampler.sample(pad, bindings);
  assert.equal(sample.neutral, true);
  assert.equal(sample.reverse, true);
  assert.equal(sample.reset, true);
  assert.equal(sample.shiftDown, true);
  assert.equal(sample.ready, true);
});

test("remapped button and axis bindings are sampled", () => {
  const pad = makePad();
  const sampler = new GamepadSampler();
  const bindings = resolveGamepadBindings({
    throttle: { kind: "axis", index: 1, sign: -1 },
    camera: { kind: "button", index: 2 },
  });
  pad.axes[1] = -0.8;
  setButton(pad, 2, 1);
  const sample = sampler.sample(pad, bindings);
  assert.ok(Math.abs(sample.throttle - 0.8) < 1e-9);
  assert.equal(sample.camera, true);
  assert.equal(sample.shiftUp, false);
});

test("profile store sanitizes malformed data and persists per device", () => {
  const storage = memoryStorage();
  assert.deepEqual(loadGamepadStore(storage).devices, {});

  storage.setItem(GAMEPAD_STORAGE_KEY, "{not json");
  assert.deepEqual(loadGamepadStore(storage).devices, {});

  const sanitized = sanitizeGamepadStore({
    version: 1,
    devices: {
      "Pad A": {
        camera: { kind: "button", index: 1 },
        steer: { kind: "axis", index: 99, sign: 1 },
        throttle: { kind: "axis", index: 2, sign: 2 },
        brake: { kind: "button", index: -1 },
        reset: { kind: "unknown", index: 0 },
      },
      "Pad B": "broken",
    },
  });
  assert.deepEqual(sanitized.devices, {
    "Pad A": {
      camera: { kind: "button", index: 1 },
    },
  });
  assert.deepEqual(sanitizeGamepadStore({ version: 2, devices: {} }).devices, {});
  assert.equal(sanitizeGamepadBinding("nope"), null);

  saveGamepadBinding(
    "Pad A",
    "camera",
    { kind: "button", index: 1 },
    storage,
  );
  saveGamepadBinding("Pad B", "camera", { kind: "button", index: 2 }, storage);
  assert.deepEqual(
    loadGamepadBindings("Pad A", storage).camera,
    { kind: "button", index: 1 },
  );
  assert.deepEqual(
    loadGamepadBindings("Pad B", storage).camera,
    { kind: "button", index: 2 },
  );
  assert.deepEqual(defaultGamepadBindings().camera, { kind: "button", index: 3 });

  assert.deepEqual(resetGamepadBindings("Pad A", storage).camera, {
    kind: "button",
    index: 3,
  });
  assert.deepEqual(
    loadGamepadBindings("Pad A", storage).camera,
    { kind: "button", index: 3 },
  );
  assert.deepEqual(
    loadGamepadBindings("Pad B", storage).camera,
    { kind: "button", index: 2 },
  );
});

test("manager auto-selects, hot-plugs, captures, persists, and resets per device", () => {
  const storage = memoryStorage();
  let pads: Array<GamepadPadLike | null> = [];
  const manager = new GamepadManager({
    storage,
    getGamepads: () => pads,
  });
  assert.equal(manager.getState().connected, false);
  assert.equal(manager.poll().sample.connected, false);

  const padA = makePad("Pad A");
  pads = [padA];
  const stateA = manager.refresh();
  assert.equal(stateA.connected, true);
  assert.equal(stateA.id, "Pad A");
  assert.equal(stateA.hasOverrides, false);
  assert.equal(manager.poll().sample.connected, true);

  manager.startCapture("camera");
  assert.equal(manager.isCaptureActive(), true);
  manager.poll();
  setButton(padA, 1, 1);
  const captured = manager.poll();
  assert.equal(captured.captured, true);
  assert.equal(manager.isCaptureActive(), false);
  assert.deepEqual(manager.getState().bindings.camera, {
    kind: "button",
    index: 1,
  });
  assert.ok(manager.getState().hasOverrides);
  const stored = loadGamepadStore(storage);
  assert.deepEqual(stored.devices["Pad A"]?.camera, {
    kind: "button",
    index: 1,
  });

  const reloaded = new GamepadManager({
    storage,
    getGamepads: () => [padA],
  });
  assert.deepEqual(reloaded.getState().bindings.camera, {
    kind: "button",
    index: 1,
  });

  const padB = makePad("Pad B");
  pads = [padB];
  const stateB = manager.refresh();
  assert.equal(manager.getState().id, "Pad B");
  assert.equal(stateB.hasOverrides, false);
  assert.deepEqual(manager.getState().bindings.camera, {
    kind: "button",
    index: 3,
  });

  manager.startCapture("throttle");
  manager.poll();
  padB.axes[1] = -0.8;
  assert.equal(manager.poll().captured, true);
  assert.deepEqual(manager.getState().bindings.throttle, {
    kind: "axis",
    index: 1,
    sign: -1,
  });

  manager.resetActiveToAuto();
  assert.equal(manager.getState().connected, true);
  assert.equal(manager.getState().hasOverrides, false);
  assert.deepEqual(manager.getState().bindings.throttle, {
    kind: "button",
    index: 7,
  });
  assert.equal(loadGamepadStore(storage).devices["Pad B"], undefined);
  assert.deepEqual(loadGamepadStore(storage).devices["Pad A"]?.camera, {
    kind: "button",
    index: 1,
  });

  pads = [];
  const disconnected = manager.refresh();
  assert.equal(disconnected.connected, false);
  assert.equal(disconnected.id, "");
  reloaded.destroy();
  manager.destroy();
});


test("manager prefers standard/real gamepads over a bogus USB speaker and picks up late devices", () => {
  const storage = memoryStorage();
  const speaker = makePad("USB Speaker", {
    index: 0,
    mapping: "",
    axes: [],
    buttons: 2,
  });
  const standard = makePad("Xbox Controller", { index: 1 });
  let pads: Array<GamepadPadLike | null> = [speaker];
  const manager = new GamepadManager({ storage, getGamepads: () => pads });
  let state = manager.getState();
  assert.equal(state.connected, true);
  assert.equal(state.id, "USB Speaker");
  assert.deepEqual(state.devices, [
    { id: "USB Speaker", index: 0, mapping: "" },
  ]);

  pads = [speaker, standard];
  state = manager.refresh();
  assert.equal(state.id, "Xbox Controller");
  assert.equal(state.index, 1);
  assert.deepEqual(state.devices, [
    { id: "USB Speaker", index: 0, mapping: "" },
    { id: "Xbox Controller", index: 1, mapping: "standard" },
  ]);

  // Reconnecting with the speaker first again still selects the standard pad.
  pads = [speaker, standard];
  const reloaded = new GamepadManager({ storage, getGamepads: () => pads });
  assert.equal(reloaded.getState().id, "Xbox Controller");
  assert.equal(reloaded.getState().devices.length, 2);

  // A real non-standard pad with axes still beats a button-only speaker.
  const nonStandard = makePad("Generic Wheel Pad", {
    index: 2,
    mapping: "",
    axes: [0, 0, 0],
    buttons: 10,
  });
  pads = [speaker, nonStandard];
  assert.equal(reloaded.refresh().id, "Generic Wheel Pad");
  reloaded.destroy();
  manager.destroy();
});

test("manager notifies when the device list changes without changing the active pad", () => {
  const storage = memoryStorage();
  const standard = makePad("Xbox Controller", { index: 1 });
  const speaker = makePad("USB Speaker", {
    index: 0,
    mapping: "",
    axes: [],
    buttons: 2,
  });
  let pads: Array<GamepadPadLike | null> = [standard];
  const manager = new GamepadManager({ storage, getGamepads: () => pads });
  const states: string[] = [];
  manager.subscribe((state) => {
    states.push(state.devices.map((device) => device.id).join(","));
  });
  assert.equal(states.length, 1);
  pads = [speaker, standard];
  manager.refresh();
  assert.equal(manager.getState().id, "Xbox Controller");
  assert.equal(states[states.length - 1], "USB Speaker,Xbox Controller");
  manager.destroy();
});

test("manager ignores disconnected entries and manual selection persists and resets to auto", () => {
  const storage = memoryStorage();
  const speaker = makePad("USB Speaker", {
    index: 0,
    mapping: "",
    axes: [],
    buttons: 2,
  });
  const standard = makePad("Xbox Controller", { index: 1 });
  const disconnected = makePad("Ghost Pad", {
    index: 2,
    mapping: "standard",
    connected: false,
  });
  let pads: Array<GamepadPadLike | null> = [null, disconnected];
  const manager = new GamepadManager({ storage, getGamepads: () => pads });
  assert.equal(manager.getState().connected, false);
  assert.deepEqual(manager.getState().devices, []);

  pads = [disconnected, speaker, standard];
  let state = manager.refresh();
  assert.equal(state.id, "Xbox Controller");
  assert.deepEqual(state.devices, [
    { id: "USB Speaker", index: 0, mapping: "" },
    { id: "Xbox Controller", index: 1, mapping: "standard" },
  ]);

  manager.selectDevice("USB Speaker");
  state = manager.getState();
  assert.equal(state.id, "USB Speaker");
  assert.equal(state.selectedDeviceId, "USB Speaker");
  assert.equal(loadGamepadStore(storage).selectedDeviceId, "USB Speaker");

  const reloaded = new GamepadManager({ storage, getGamepads: () => pads });
  assert.equal(reloaded.getState().id, "USB Speaker");
  assert.equal(reloaded.getState().selectedDeviceId, "USB Speaker");

  // If the chosen device disconnects, auto selection takes over but the
  // remembered preference returns when it reconnects.
  pads = [standard];
  assert.equal(reloaded.refresh().id, "Xbox Controller");
  assert.equal(reloaded.getState().selectedDeviceId, "USB Speaker");
  pads = [speaker, standard];
  assert.equal(reloaded.refresh().id, "USB Speaker");

  reloaded.selectDevice(null);
  assert.equal(reloaded.getState().selectedDeviceId, null);
  assert.equal(reloaded.getState().id, "Xbox Controller");
  assert.equal(loadGamepadStore(storage).selectedDeviceId, undefined);

  reloaded.destroy();
  manager.destroy();
});

test("partial store data without selectedDeviceId still loads", () => {
  const storage = memoryStorage();
  storage.setItem(
    GAMEPAD_STORAGE_KEY,
    JSON.stringify({
      version: 1,
      devices: { "Xbox Controller": { camera: { kind: "button", index: 2 } } },
    }),
  );
  const store = loadGamepadStore(storage);
  assert.equal(store.selectedDeviceId, undefined);
  assert.deepEqual(store.devices["Xbox Controller"]?.camera, {
    kind: "button",
    index: 2,
  });
  const standard = makePad("Xbox Controller", { index: 0 });
  const manager = new GamepadManager({
    storage,
    getGamepads: () => [standard],
  });
  assert.equal(manager.getState().id, "Xbox Controller");
  assert.deepEqual(manager.getState().bindings.camera, {
    kind: "button",
    index: 2,
  });
  assert.equal(manager.getState().selectedDeviceId, null);

  const sanitized = sanitizeGamepadStore({
    version: 1,
    devices: {},
    selectedDeviceId: 42,
  });
  assert.equal(sanitized.selectedDeviceId, undefined);
  manager.destroy();
});
