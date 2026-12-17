import test from "node:test";
import assert from "node:assert/strict";

import { WheelFfb, selectFfbBase } from "../src/input/wheel-ffb.ts";
import { writeFfb } from "../src/sim/sab.ts";

const STALE_MS = 50;

test("fresh active mailbox torque wins over telemetry", () => {
  const selection = selectFfbBase(
    { torque: 0.6, timestampSeconds: 100, active: true },
    100.01,
    { base: -0.3, ageMs: 5 },
    STALE_MS,
  );
  assert.equal(selection.source, "mailbox");
  assert.equal(selection.fresh, true);
  assert.equal(selection.base, 0.6);
});

for (const [label, mailbox] of [
  ["absent", null],
  ["inactive", { torque: 0.6, timestampSeconds: 100, active: false }],
  ["stale", { torque: 0.6, timestampSeconds: 100, active: true }],
] as const) {
  test(`${label} mailbox falls back to fresh telemetry base`, () => {
    const nowSeconds = label === "stale" ? 101 : 100;
    const selection = selectFfbBase(
      mailbox,
      nowSeconds,
      { base: -0.3, ageMs: 10 },
      STALE_MS,
    );
    assert.equal(selection.source, "telemetry");
    assert.equal(selection.fresh, true);
    assert.equal(selection.base, -0.3);
  });
}

test("stops only when neither source is fresh", () => {
  const selection = selectFfbBase(
    { torque: 0.6, timestampSeconds: 100, active: true },
    101,
    { base: -0.3, ageMs: STALE_MS + 1 },
    STALE_MS,
  );
  assert.equal(selection.source, "none");
  assert.equal(selection.fresh, false);
  assert.equal(selection.base, 0);
});

function ffbHarness() {
  const sab = new SharedArrayBuffer(4096);
  const forceCalls: number[] = [];
  let stopEffectsCount = 0;
  const ffb = {
    constantFast(value: number) {
      forceCalls.push(value);
      return Promise.resolve();
    },
    stop() {
      return Promise.resolve();
    },
  };
  const session = {
    isConnected: true,
    ffb,
    stopEffects() {
      stopEffectsCount += 1;
      return Promise.resolve();
    },
  };
  const entry = {
    id: "fake-ffb",
    name: "Fake Wheel",
    driver: "wheel",
    capabilities: { ffb: true, steering: true, profile: "fake" },
    session,
  };
  const manager = {
    get isConnected() {
      return true;
    },
    get sessions() {
      return new Map([["fake-ffb", entry]]);
    },
    get sessionList() {
      return [entry];
    },
    get channels() {
      return {};
    },
    get wheel() {
      return session;
    },
    getFfb: () => ({ device: "fake-ffb", gain: 1, invert: false }),
    getCalibration: () => ({
      device: "fake-steer",
      deadzone: 0.02,
      maxRotation: 900,
      saturation: 1,
      invert: false,
    }),
    setFfb: () => {},
    setCalibration: () => {},
    on: () => manager,
    stop: () => Promise.resolve(),
    constantFast: (value: number) => ffb.constantFast(value),
  };
  const wheel = new WheelFfb(sab);
  (wheel as any).manager = manager;
  return {
    wheel,
    sab,
    forceCalls,
    stopEffectsCount: () => stopEffectsCount,
  };
}

test("FFB gate suppresses fresh mailbox and telemetry force while inactive", () => {
  const { wheel, sab, forceCalls, stopEffectsCount } = ffbHarness();
  assert.equal(wheel.ffbActive, true);

  writeFfb(sab, 0.5, true);
  (wheel as any).tick();
  assert.equal(forceCalls.length, 1);
  assert.ok(forceCalls[0] > 0);

  wheel.setFfbActive(false);
  assert.equal(wheel.ffbActive, false);
  assert.equal(stopEffectsCount(), 1);
  assert.equal(wheel.status().output, 0);
  assert.equal(wheel.status().base, 0);
  // Repeating the inactive gate is effect-free.
  wheel.setFfbActive(false);
  assert.equal(stopEffectsCount(), 1);

  // A fresh mailbox sample cannot reapply force while inactive.
  writeFfb(sab, -0.7, true);
  (wheel as any).tick();
  assert.equal(forceCalls.length, 1);
  assert.equal(wheel.status().output, 0);
  assert.equal(wheel.status().base, 0);

  // Fresh telemetry cannot reapply force while inactive either.
  wheel.updateTelemetry({
    speedMps: 10,
    steeringRackTorque: 8,
    wheels: [],
  });
  (wheel as any).tick();
  assert.equal(forceCalls.length, 1);
  assert.equal(wheel.status().output, 0);
  assert.equal(wheel.status().base, 0);

  // Re-enabling clears stale state and resumes from the fresh source.
  wheel.setFfbActive(true);
  assert.equal(wheel.ffbActive, true);
  (wheel as any).tick();
  assert.equal(forceCalls.length, 2);
  assert.ok(Number.isFinite(forceCalls[1]));

  // A later inactive transition stops effects and clears output again.
  wheel.setFfbActive(false);
  assert.equal(stopEffectsCount(), 2);
  assert.equal(wheel.status().output, 0);
  assert.equal(wheel.status().base, 0);
});
