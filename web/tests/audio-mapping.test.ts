import test from "node:test";
import assert from "node:assert/strict";

import {
  CAR_MAPPINGS,
  ENGINE_TRIM,
  MASTER_GAIN,
  SAMPLE_ENGINE_TRIM,
  sampleEngineGain,
  samplePlaybackRate,
  sampleSourcePaths,
} from "../src/audio/sample-engine-audio.ts";
import { DEFAULT_AUDIO_TUNING } from "../src/audio/audio-tuning.ts";
import {
  DEFAULT_SURFACE_TUNING,
  ROAD_NOISE_GAIN_SCALE,
} from "../src/audio/surface-audio.ts";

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

test("Lancia Delta HF Integrale Evo 2 inline-4 maps idle and redline", () => {
  approx(samplePlaybackRate("lancia-delta-evo2", "i4", 900), 0.35);
  approx(samplePlaybackRate("lancia-delta-evo2", "i4", 6500), 1.05);
  assert.ok(samplePlaybackRate("lancia-delta-evo2", "i4", 3500) > 0.35);
  assert.ok(samplePlaybackRate("lancia-delta-evo2", "i4", 3500) < 1.05);
});

test("Lotus 3-Eleven maps idle and redline to a high-revving V6 range", () => {
  approx(samplePlaybackRate("lotus-3-eleven", "v6", 1000), 0.45);
  approx(samplePlaybackRate("lotus-3-eleven", "v6", 7500), 1.45);
  assert.ok(samplePlaybackRate("lotus-3-eleven", "v6", 4000) > 0.45);
  assert.ok(samplePlaybackRate("lotus-3-eleven", "v6", 4000) < 1.45);
});

test("unknown car with v6 uses the fallback engine profile", () => {
  const rate = samplePlaybackRate("unknown-car", "v6", 3000);
  approx(rate, 1);
});

test("unknown car with rotary2 still clamps to the generic fallback", () => {
  const rate = samplePlaybackRate("unknown-car", "rotary2", 900);
  approx(rate, 0.7);
});


test("Lotus 3-Eleven and generic V6 use the baked V6 loop, never a V8", () => {
  for (const [car, engine] of [
    ["lotus-3-eleven", "v6"],
    ["unknown-car", "v6"],
  ]) {
    const paths = sampleSourcePaths(car, engine);
    assert.equal(paths.recorded, "fallback/v6.wav");
    assert.equal(paths.fallback, "fallback/v6.wav");
    assert.ok(!paths.recorded.includes("v8"));
    assert.ok(!paths.fallback.includes("v8"));
  }
});

test("other cars keep their recorded Speed Dreams sources", () => {
  const v8 = sampleSourcePaths("shelby-gt500", "v8cross");
  assert.equal(v8.recorded, "speed-dreams/v8-ears68.wav");
  assert.equal(v8.fallback, "fallback/v8cross.wav");
  const rotary = sampleSourcePaths("mazda-rx7", "rotary2");
  assert.equal(rotary.recorded, "speed-dreams/rotary2.wav");
  assert.equal(rotary.fallback, "fallback/rotary2.wav");
});

test("all car mappings use the raised engine gain", () => {
  const entries = Object.entries(CAR_MAPPINGS);
  assert.ok(entries.length >= 15);
  for (const [car, mapping] of entries) {
    approx(mapping.gain, 0.38);
    approx(sampleEngineGain(car, 1), 0.38);
  }
  approx(ENGINE_TRIM, 0.75);
  approx(sampleEngineGain("unknown-car", 1), 0.75);
  approx(sampleEngineGain("unknown-car", 0), 0.75 * 0.45);
  assert.ok(sampleEngineGain("unknown-car", 0.5) < sampleEngineGain("unknown-car", 1));
});

test("engine path gain keeps limiter and master headroom", () => {
  approx(SAMPLE_ENGINE_TRIM, 1.7);
  assert.ok(MASTER_GAIN <= 0.25);
  for (const car of Object.keys(CAR_MAPPINGS)) {
    const worst = sampleEngineGain(car, 1) * SAMPLE_ENGINE_TRIM * MASTER_GAIN;
    assert.ok(worst < 0.2, `mapped engine peak multiplier ${worst} for ${car}`);
  }
  assert.ok(ENGINE_TRIM * SAMPLE_ENGINE_TRIM * MASTER_GAIN < 0.35);
});

test("tyre and road noise gains are reduced about half", () => {
  approx(DEFAULT_SURFACE_TUNING.tireGain, 0.66);
  assert.ok(DEFAULT_SURFACE_TUNING.tireGain > 0.55);
  assert.ok(DEFAULT_SURFACE_TUNING.tireGain < 0.8);
  approx(ROAD_NOISE_GAIN_SCALE, 0.55);
  assert.ok(ROAD_NOISE_GAIN_SCALE > 0.45 && ROAD_NOISE_GAIN_SCALE < 0.65);
});

test("generated EngineSim path raises master gain without clipping", () => {
  approx(DEFAULT_AUDIO_TUNING.masterGain, 0.45);
  assert.ok(DEFAULT_AUDIO_TUNING.masterGain > 0.35);
  assert.ok(DEFAULT_AUDIO_TUNING.masterGain <= 0.5);
  approx(DEFAULT_AUDIO_TUNING.tireGain, DEFAULT_SURFACE_TUNING.tireGain);
});
