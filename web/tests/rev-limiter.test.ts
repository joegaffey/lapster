import test from "node:test";
import assert from "node:assert/strict";

import { revLimiterCue } from "../src/audio/rev-limiter.ts";

test("stutters at and just below redline while on throttle", () => {
  assert.equal(revLimiterCue(8_000, 8_000, 1), true);
  assert.equal(revLimiterCue(7_800, 8_000, 1), true);
  assert.equal(revLimiterCue(7_850, 8_000, 0.2), true);
});

test("stays quiet when off throttle", () => {
  assert.equal(revLimiterCue(8_000, 8_000, 0), false);
  assert.equal(revLimiterCue(8_000, 8_000, 0.05), false);
});

test("stays quiet when redline is invalid", () => {
  assert.equal(revLimiterCue(8_000, Number.NaN, 1), false);
  assert.equal(revLimiterCue(8_000, Number.POSITIVE_INFINITY, 1), false);
  assert.equal(revLimiterCue(8_000, 0, 1), false);
  assert.equal(revLimiterCue(8_000, -1, 1), false);
});

test("stays quiet at a lower rpm", () => {
  assert.equal(revLimiterCue(6_000, 8_000, 1), false);
  assert.equal(revLimiterCue(7_700, 8_000, 1), false);
});
