import test from "node:test";
import assert from "node:assert/strict";

import {
  DEFAULT_ASSIST_PROFILE,
  assistStorageKey,
  defaultAssistProfile,
  globalSettingsForStorage,
  resolveAssistProfile,
  type AssistProfile,
} from "../src/ui/assists-defaults.ts";

const roadDefaults = defaultAssistProfile("road");

test("drift defaults disable traction, stability, auto gears, and auto clutch", () => {
  const drift = resolveAssistProfile(roadDefaults, "drift");
  assert.equal(drift.tc, false);
  assert.equal(drift.esc, false);
  assert.equal(drift.abs, true);
  assert.equal(drift.autoGears, false);
  assert.equal(drift.autoClutch, false);
  assert.deepEqual(drift, {
    ...roadDefaults,
    tc: false,
    esc: false,
    autoGears: false,
    autoClutch: false,
  });
  assert.deepEqual(defaultAssistProfile("drift"), drift);
});

test("road and gp defaults keep auto gears and auto clutch on", () => {
  assert.deepEqual(resolveAssistProfile(roadDefaults, "road"), roadDefaults);
  assert.deepEqual(defaultAssistProfile("road"), roadDefaults);
  assert.equal(roadDefaults.tc, true);
  assert.equal(roadDefaults.esc, true);
  assert.equal(roadDefaults.abs, true);
  assert.equal(roadDefaults.autoGears, true);
  assert.equal(roadDefaults.autoClutch, true);

  const gp = defaultAssistProfile("gp67");
  assert.equal(gp.tc, true);
  assert.equal(gp.esc, true);
  assert.equal(gp.abs, true);
  assert.equal(gp.autoGears, true);
  assert.equal(gp.autoClutch, true);
  assert.deepEqual(gp, roadDefaults);
});

test("stored drift profile overrides defaults", () => {
  const stored: AssistProfile = {
    ...roadDefaults,
    tc: true,
    tcStrength: 0.8,
    abs: false,
    esc: true,
    escStrength: 0.7,
    autoGears: true,
    autoClutch: true,
    steeringSensitivity: 1.4,
  };
  const resolved = resolveAssistProfile(roadDefaults, "drift", stored);
  assert.deepEqual(resolved, stored);
  assert.equal(resolved.autoGears, true);
  assert.equal(resolved.autoClutch, true);
});

test("old stored drift profile without auto fields gets drift defaults off", () => {
  const legacy = {
    tcStrength: 0.6,
    abs: false,
    escStrength: 0.4,
    steeringSensitivity: 1.2,
  };
  const drift = resolveAssistProfile(roadDefaults, "drift", legacy);
  assert.equal(drift.autoGears, false);
  assert.equal(drift.autoClutch, false);
  assert.equal(drift.tc, false);
  assert.equal(drift.esc, false);
  assert.equal(drift.abs, false);
});

test("drift values do not leak into road", () => {
  const stored: AssistProfile = {
    ...roadDefaults,
    tc: true,
    abs: false,
    esc: true,
    autoGears: false,
    autoClutch: false,
  };
  const drift = resolveAssistProfile(roadDefaults, "drift", stored);
  const road = resolveAssistProfile(roadDefaults, "road");

  assert.deepEqual(road, roadDefaults);
  assert.equal(road.tc, true);
  assert.equal(road.esc, true);
  assert.equal(road.abs, true);
  assert.equal(road.autoGears, true);
  assert.equal(road.autoClutch, true);
  assert.notDeepEqual(road, drift);
  assert.equal(assistStorageKey("drift"), "lapster.assists.drift.v1");
  assert.equal(assistStorageKey("road"), "lapster.assists.road.v1");
});

test("drift assists stay out of the global settings store", () => {
  const storage = new Map<string, string>();
  const globalKey = "lapster.settings.v3";
  const globalSettings = {
    ...DEFAULT_ASSIST_PROFILE,
    steeringRate: 6,
    environmentShadows: "hybrid",
  };
  const driftProfile = resolveAssistProfile(DEFAULT_ASSIST_PROFILE, "drift");

  // A Drift apply persists its profile per category and normalizes the global
  // settings copy so a later Road load cannot inherit TC/ESC/Auto off.
  storage.set(
    globalKey,
    JSON.stringify(globalSettingsForStorage({ ...globalSettings, ...driftProfile })),
  );
  storage.set(assistStorageKey("drift"), JSON.stringify(driftProfile));

  const storedGlobal = JSON.parse(storage.get(globalKey)!);
  assert.deepEqual(
    {
      tc: storedGlobal.tc,
      tcStrength: storedGlobal.tcStrength,
      abs: storedGlobal.abs,
      esc: storedGlobal.esc,
      escStrength: storedGlobal.escStrength,
      autoGears: storedGlobal.autoGears,
      autoClutch: storedGlobal.autoClutch,
      steeringSensitivity: storedGlobal.steeringSensitivity,
    },
    DEFAULT_ASSIST_PROFILE,
  );

  const drift = resolveAssistProfile(
    DEFAULT_ASSIST_PROFILE,
    "drift",
    JSON.parse(storage.get(assistStorageKey("drift"))!),
  );
  const road = resolveAssistProfile(storedGlobal, "road");

  assert.equal(drift.tc, false);
  assert.equal(drift.esc, false);
  assert.equal(drift.abs, true);
  assert.equal(drift.autoGears, false);
  assert.equal(drift.autoClutch, false);
  assert.equal(road.tc, true);
  assert.equal(road.esc, true);
  assert.equal(road.abs, true);
  assert.equal(road.autoGears, true);
  assert.equal(road.autoClutch, true);
});
