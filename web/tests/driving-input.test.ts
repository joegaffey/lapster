import test from "node:test";
import assert from "node:assert/strict";

import {
  DEFAULT_DRIVING_INPUT_PREFERENCE,
  DRIVING_INPUT_STORAGE_KEY,
  drivingInputStatusText,
  drivingInputStorageKey,
  loadDrivingInputPreference,
  resolveDrivingInput,
  sanitizeDrivingInputPreference,
  sanitizeDrivingInputStore,
  saveDrivingInputPreference,
  type StorageLike,
} from "../src/input/driving-input.ts";

function memoryStorage(): StorageLike {
  const values = new Map<string, string>();
  return {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => {
      values.set(key, value);
    },
    removeItem: (key) => {
      values.delete(key);
    },
  };
}

test("resolveDrivingInput auto prefers wheel, then gamepad, then keyboard", () => {
  assert.equal(
    resolveDrivingInput("auto", {
      wheelHasSteering: true,
      gamepadConnected: true,
    }),
    "wheel",
  );
  assert.equal(
    resolveDrivingInput("auto", {
      wheelHasSteering: false,
      gamepadConnected: true,
    }),
    "gamepad",
  );
  assert.equal(
    resolveDrivingInput("auto", {
      wheelHasSteering: true,
      gamepadConnected: false,
    }),
    "wheel",
  );
  assert.equal(
    resolveDrivingInput("auto", {
      wheelHasSteering: false,
      gamepadConnected: false,
    }),
    "keyboard",
  );
});

test("resolveDrivingInput explicit sources fall back to keyboard when unavailable", () => {
  assert.equal(
    resolveDrivingInput("wheel", {
      wheelHasSteering: true,
      gamepadConnected: false,
    }),
    "wheel",
  );
  assert.equal(
    resolveDrivingInput("wheel", {
      wheelHasSteering: false,
      gamepadConnected: true,
    }),
    "keyboard",
  );
  assert.equal(
    resolveDrivingInput("wheel", {
      wheelHasSteering: false,
      gamepadConnected: false,
    }),
    "keyboard",
  );
  assert.equal(
    resolveDrivingInput("gamepad", {
      wheelHasSteering: true,
      gamepadConnected: true,
    }),
    "gamepad",
  );
  assert.equal(
    resolveDrivingInput("gamepad", {
      wheelHasSteering: true,
      gamepadConnected: false,
    }),
    "keyboard",
  );
  assert.equal(
    resolveDrivingInput("gamepad", {
      wheelHasSteering: false,
      gamepadConnected: false,
    }),
    "keyboard",
  );
  assert.equal(
    resolveDrivingInput("keyboard", {
      wheelHasSteering: true,
      gamepadConnected: true,
    }),
    "keyboard",
  );
});

test("status text distinguishes active sources from explicit fallbacks", () => {
  assert.equal(
    drivingInputStatusText("auto", {
      wheelHasSteering: true,
      gamepadConnected: true,
    }),
    "Active: Wheel",
  );
  assert.equal(
    drivingInputStatusText("auto", {
      wheelHasSteering: false,
      gamepadConnected: true,
    }),
    "Active: Gamepad",
  );
  assert.equal(
    drivingInputStatusText("auto", {
      wheelHasSteering: false,
      gamepadConnected: false,
    }),
    "Active: Keyboard",
  );
  assert.equal(
    drivingInputStatusText("wheel", {
      wheelHasSteering: false,
      gamepadConnected: true,
    }),
    "Wheel unavailable — using keyboard",
  );
  assert.equal(
    drivingInputStatusText("gamepad", {
      wheelHasSteering: true,
      gamepadConnected: false,
    }),
    "Gamepad unavailable — using keyboard",
  );
});

test("sanitizeDrivingInputPreference and store sanitize unknown values", () => {
  assert.equal(sanitizeDrivingInputPreference("auto"), "auto");
  assert.equal(sanitizeDrivingInputPreference("wheel"), "wheel");
  assert.equal(sanitizeDrivingInputPreference("gamepad"), "gamepad");
  assert.equal(sanitizeDrivingInputPreference("keyboard"), "keyboard");
  assert.equal(sanitizeDrivingInputPreference("mouse"), "auto");
  assert.equal(sanitizeDrivingInputPreference(""), "auto");
  assert.equal(sanitizeDrivingInputPreference(null), "auto");
  assert.equal(sanitizeDrivingInputPreference(42), "auto");
  assert.equal(sanitizeDrivingInputPreference(["wheel"]), "auto");
  assert.deepEqual(sanitizeDrivingInputStore({ version: 1, preference: "gamepad" }), {
    version: 1,
    preference: "gamepad",
  });
  assert.deepEqual(sanitizeDrivingInputStore({ version: 1, preference: "nope" }), {
    version: 1,
    preference: "auto",
  });
  assert.deepEqual(sanitizeDrivingInputStore({ version: 2, preference: "wheel" }), {
    version: 1,
    preference: "auto",
  });
  assert.deepEqual(sanitizeDrivingInputStore("wheel"), {
    version: 1,
    preference: "auto",
  });
  assert.deepEqual(sanitizeDrivingInputStore(null), {
    version: 1,
    preference: "auto",
  });
});

test("load and save handle defaults, bad JSON, unknown values, and dev keys", () => {
  const storage = memoryStorage();
  assert.equal(loadDrivingInputPreference(storage), DEFAULT_DRIVING_INPUT_PREFERENCE);
  assert.equal(
    drivingInputStorageKey(false),
    DRIVING_INPUT_STORAGE_KEY,
  );
  assert.equal(drivingInputStorageKey(true), "lapster.driving-input.dev.v1");

  saveDrivingInputPreference("wheel", storage);
  assert.equal(loadDrivingInputPreference(storage), "wheel");
  assert.deepEqual(
    JSON.parse(storage.getItem(DRIVING_INPUT_STORAGE_KEY) ?? "null"),
    { version: 1, preference: "wheel" },
  );

  saveDrivingInputPreference("gamepad", storage, drivingInputStorageKey(true));
  assert.equal(loadDrivingInputPreference(storage), "wheel");
  assert.equal(
    loadDrivingInputPreference(storage, drivingInputStorageKey(true)),
    "gamepad",
  );

  storage.setItem(DRIVING_INPUT_STORAGE_KEY, "{bad json");
  assert.equal(loadDrivingInputPreference(storage), "auto");
  storage.setItem(
    DRIVING_INPUT_STORAGE_KEY,
    JSON.stringify({ version: 1, preference: "joystick" }),
  );
  assert.equal(loadDrivingInputPreference(storage), "auto");
  storage.setItem(
    DRIVING_INPUT_STORAGE_KEY,
    JSON.stringify({ version: 99, preference: "keyboard" }),
  );
  assert.equal(loadDrivingInputPreference(storage), "auto");
});

test("storage failures fall back safely", () => {
  const throwing: StorageLike = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
    removeItem: () => {},
  };
  assert.equal(loadDrivingInputPreference(throwing), "auto");
  assert.doesNotThrow(() => saveDrivingInputPreference("wheel", throwing));
  assert.equal(loadDrivingInputPreference(null), "auto");
});
