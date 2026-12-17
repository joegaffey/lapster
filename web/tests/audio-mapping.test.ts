import test from "node:test";
import assert from "node:assert/strict";

import { samplePlaybackRate } from "../src/audio/sample-engine-audio.ts";

function approx(actual: number, expected: number, epsilon = 1e-6): void {
  assert.ok(
    Math.abs(actual - expected) <= epsilon,
    `expected ${expected} +/- ${epsilon}, got ${actual}`,
  );
}

test("RX-7 drift and stock map 900 rpm to the low idle rate", () => {
  approx(samplePlaybackRate("mazda-rx7-drift", "rotary2", 900), 0.3);
  approx(samplePlaybackRate("mazda-rx7", "rotary2", 900), 0.3);
  // Both must stay far below the generic 0.7 fallback at idle.
  assert.ok(samplePlaybackRate("mazda-rx7-drift", "rotary2", 900) < 0.7);
  assert.ok(samplePlaybackRate("mazda-rx7", "rotary2", 900) < 0.7);
});

test("RX-7 drift and stock map redline to their own high rates", () => {
  approx(samplePlaybackRate("mazda-rx7-drift", "rotary2", 8500), 0.85);
  approx(samplePlaybackRate("mazda-rx7", "rotary2", 8000), 0.8);
});

test("Skort inline-4 maps idle and redline to its own rate range", () => {
  approx(samplePlaybackRate("skort", "i4", 1100), 0.35);
  approx(samplePlaybackRate("skort", "i4", 8500), 1.05);
});

test("unknown car with rotary2 still clamps to the generic fallback", () => {
  const rate = samplePlaybackRate("unknown-car", "rotary2", 900);
  approx(rate, 0.7);
});
