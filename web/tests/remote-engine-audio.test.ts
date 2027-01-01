import test from "node:test";
import assert from "node:assert/strict";

import {
  distanceGain,
  liteGain,
  REMOTE_MASTER_GAIN,
  REMOTE_ROAD_GAIN,
  REMOTE_TIRE_SQUEAL_GAIN,
} from "../src/audio/remote-engine-mix.ts";

test("close idle lite voice stays audible", () => {
  const gain = liteGain(distanceGain(2), 900, 0);
  assert.ok(gain >= 0.15, `expected close idle gain >= 0.15, got ${gain}`);
  assert.ok(gain <= 1);
});

test("throttle and rpm raise the lite voice but stay clamped", () => {
  const idle = liteGain(distanceGain(2), 900, 0);
  const loaded = liteGain(distanceGain(2), 7_000, 1);
  assert.ok(loaded > idle);
  assert.ok(loaded <= 1);
});

test("lite voice is silent at and beyond the audible radius", () => {
  assert.equal(liteGain(distanceGain(250), 900, 1), 0);
  assert.equal(liteGain(distanceGain(1_000), 900, 1), 0);
  assert.equal(distanceGain(Number.POSITIVE_INFINITY), 0);
});


test("remote master gain is raised while distance falloff still bounds it", () => {
  assert.ok(
    Math.abs(REMOTE_MASTER_GAIN - 0.42) <= 1e-6,
    `expected remote master 0.42, got ${REMOTE_MASTER_GAIN}`,
  );
  assert.ok(Math.abs(distanceGain(0) - REMOTE_MASTER_GAIN) <= 1e-6);
  for (const distance of [0, 2, 25, 100, 249]) {
    const gain = distanceGain(distance);
    assert.ok(gain >= 0 && gain <= REMOTE_MASTER_GAIN);
  }
});

test("remote tyre squeal and road noise are reduced about half", () => {
  assert.ok(
    Math.abs(REMOTE_TIRE_SQUEAL_GAIN - 0.45) <= 1e-6,
    `expected remote squeal gain 0.45, got ${REMOTE_TIRE_SQUEAL_GAIN}`,
  );
  assert.ok(
    Math.abs(REMOTE_ROAD_GAIN - 0.08) <= 1e-6,
    `expected remote road gain 0.08, got ${REMOTE_ROAD_GAIN}`,
  );
  assert.ok(REMOTE_TIRE_SQUEAL_GAIN <= 0.5);
  assert.ok(REMOTE_ROAD_GAIN <= 0.1);
  assert.ok(REMOTE_TIRE_SQUEAL_GAIN > 0);
  assert.ok(REMOTE_ROAD_GAIN > 0);
});

test("remote lite voice never clips at any distance or load", () => {
  for (const distance of [0, 1, 2, 10, 50, 200]) {
    for (const rpm of [0, 900, 7_000, 20_000]) {
      for (const throttle of [0, 0.5, 1]) {
        const gain = liteGain(distanceGain(distance), rpm, throttle);
        assert.ok(gain >= 0 && gain <= 1, `gain ${gain} out of bounds`);
      }
    }
  }
});
