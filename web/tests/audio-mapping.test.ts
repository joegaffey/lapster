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

test("Mercedes-Benz 190E Evo II inline-4 maps idle and redline", () => {
  approx(samplePlaybackRate("mercedes-190e-evo2", "i4", 900), 0.35);
  approx(samplePlaybackRate("mercedes-190e-evo2", "i4", 7500), 1.05);
  assert.ok(samplePlaybackRate("mercedes-190e-evo2", "i4", 4000) > 0.35);
  assert.ok(samplePlaybackRate("mercedes-190e-evo2", "i4", 4000) < 1.05);
});

test("Shelby GT500 maps idle and redline to its own rate range", () => {
  approx(samplePlaybackRate("shelby-gt500", "v8cross", 750), 0.35);
  approx(samplePlaybackRate("shelby-gt500", "v8cross", 6000), 1.1);
});

test("Honda S2000 GT maps idle and redline", () => {
  approx(samplePlaybackRate("honda-s2000-gt", "i4", 900), 0.35);
  approx(samplePlaybackRate("honda-s2000-gt", "i4", 8300), 1.05);
  assert.ok(samplePlaybackRate("honda-s2000-gt", "i4", 4500) > 0.35);
  assert.ok(samplePlaybackRate("honda-s2000-gt", "i4", 4500) < 1.05);
});

test("Renault Clio Cup maps idle and redline", () => {
  approx(samplePlaybackRate("renault-clio-cup", "i4", 1000), 0.35);
  approx(samplePlaybackRate("renault-clio-cup", "i4", 8000), 1.05);
  assert.ok(samplePlaybackRate("renault-clio-cup", "i4", 4500) > 0.35);
  assert.ok(samplePlaybackRate("renault-clio-cup", "i4", 4500) < 1.05);
});

test("Lotus 3-Eleven maps idle and redline", () => {
  approx(samplePlaybackRate("lotus-3-eleven", "v6", 1000), 0.35);
  approx(samplePlaybackRate("lotus-3-eleven", "v6", 7500), 1.05);
  assert.ok(samplePlaybackRate("lotus-3-eleven", "v6", 4000) > 0.35);
  assert.ok(samplePlaybackRate("lotus-3-eleven", "v6", 4000) < 1.05);
});

test("unknown car with v6 uses the fallback engine profile", () => {
  const rate = samplePlaybackRate("unknown-car", "v6", 3000);
  approx(rate, 1);
});

test("unknown car with rotary2 still clamps to the generic fallback", () => {
  const rate = samplePlaybackRate("unknown-car", "rotary2", 900);
  approx(rate, 0.7);
});
