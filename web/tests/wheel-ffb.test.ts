import test from "node:test";
import assert from "node:assert/strict";

import { selectFfbBase } from "../src/input/wheel-ffb.ts";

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
