import test from "node:test";
import assert from "node:assert/strict";

import {
  CONTACT_SOUND_RADIUS_M,
  contactNearPoint,
  isPlayerContact,
  parseContactEvent,
  parseContacts,
  shouldPlayContactSound,
  type ContactEvent,
} from "../src/sim/contacts.ts";
import {
  buildRemoteProxyUpdate,
  parseContactDelay,
  parseContactMode,
  REMOTE_RECOVER_MS,
  REMOTE_STALE_MS,
  RemoteFreshness,
} from "../src/sim/remote-contact.ts";
import { SNAPSHOT_STATE } from "../src/types/asset-layout.ts";

function validContact(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    a: 0,
    b: 1,
    point: [1, 0.5, -2],
    normal: [0, 0, 1],
    speed: 3.2,
    tick: 1234,
    ...overrides,
  };
}

test("parses a valid contact event", () => {
  const contact = parseContactEvent(validContact());
  assert.deepEqual(contact, {
    a: 0,
    b: 1,
    point: [1, 0.5, -2],
    normal: [0, 0, 1],
    speed: 3.2,
    tick: 1234,
  });
});

test("rejects malformed contact entries", () => {
  assert.equal(parseContactEvent(null), null);
  assert.equal(parseContactEvent([]), null);
  assert.equal(parseContactEvent({}), null);
  assert.equal(parseContactEvent(validContact({ a: -1 })), null);
  assert.equal(parseContactEvent(validContact({ b: 1.5 })), null);
  assert.equal(parseContactEvent(validContact({ a: 2, b: 2 })), null);
  assert.equal(parseContactEvent(validContact({ speed: Number.NaN })), null);
  assert.equal(parseContactEvent(validContact({ speed: -0.1 })), null);
  assert.equal(parseContactEvent(validContact({ tick: -1 })), null);
  assert.equal(parseContactEvent(validContact({ tick: 1.5 })), null);
  assert.equal(parseContactEvent(validContact({ point: [0, 1] })), null);
  assert.equal(parseContactEvent(validContact({ point: [0, 1, Number.NaN] })), null);
  assert.equal(parseContactEvent(validContact({ normal: [0, 0, Number.POSITIVE_INFINITY] })), null);
  assert.equal(parseContactEvent(validContact({ normal: "up" })), null);
});

test("drops malformed entries and keeps valid ones", () => {
  const contacts = parseContacts([
    validContact(),
    null,
    validContact({ a: 1, b: 2, speed: 1 }),
    validContact({ a: 0, b: 0 }),
    validContact({ speed: Number.POSITIVE_INFINITY }),
    validContact({ a: 0, b: 3, speed: 5 }),
  ]);
  assert.equal(contacts.length, 3);
  assert.deepEqual(
    contacts.map((contact) => [contact.a, contact.b, contact.speed]),
    [
      [0, 1, 3.2],
      [1, 2, 1],
      [0, 3, 5],
    ],
  );
});

test("empty and non-array payloads produce no contacts", () => {
  assert.deepEqual(parseContacts([]), []);
  assert.deepEqual(parseContacts(null), []);
  assert.deepEqual(parseContacts({ contacts: [] }), []);
  assert.deepEqual(parseContacts("[]"), []);
});

test("gates audio to player contacts or contacts near the player", () => {
  const player: ContactEvent = {
    a: 0,
    b: 1,
    point: [100, 0, 100],
    normal: [0, 0, 1],
    speed: 2,
    tick: 1,
  };
  const aiPairFar: ContactEvent = {
    a: 1,
    b: 2,
    point: [100, 0, 100],
    normal: [0, 0, 1],
    speed: 2,
    tick: 2,
  };
  const aiPairNear: ContactEvent = {
    ...aiPairFar,
    point: [3, 50, 4],
  };

  assert.equal(isPlayerContact(player), true);
  assert.equal(isPlayerContact(aiPairFar), false);
  assert.equal(shouldPlayContactSound(player, null), true);
  assert.equal(shouldPlayContactSound(aiPairFar, null), false);
  assert.equal(shouldPlayContactSound(aiPairFar, [0, 0, 0]), false);
  assert.equal(shouldPlayContactSound(aiPairNear, [0, 0, 0]), true);
  assert.equal(contactNearPoint(aiPairNear, [0, 0, 0]), true);
  assert.equal(contactNearPoint(aiPairNear, [0, 0, 0], 4), false);
});

test("nearby check ignores height and distance beyond the radius", () => {
  const contact: ContactEvent = {
    a: 1,
    b: 2,
    point: [CONTACT_SOUND_RADIUS_M, 25, 0],
    normal: [0, 0, 1],
    speed: 4,
    tick: 3,
  };
  assert.equal(contactNearPoint(contact, [0, -25, 0]), true);
  assert.equal(contactNearPoint(contact, [CONTACT_SOUND_RADIUS_M, -25, 0]), true);
  assert.equal(
    contactNearPoint(contact, [CONTACT_SOUND_RADIUS_M * 2 + 1, 0, 0]),
    false,
  );
});

test("contact mode defaults to proxy and only observe is recognised", () => {
  assert.equal(parseContactMode(null), "proxy");
  assert.equal(parseContactMode(""), "proxy");
  assert.equal(parseContactMode("ghost"), "proxy");
  assert.equal(parseContactMode("OBSERVE"), "proxy");
  assert.equal(parseContactMode("proxy"), "proxy");
  assert.equal(parseContactMode("observe"), "observe");
});

test("contact interpolation delay accepts only the tuned values", () => {
  assert.equal(parseContactDelay(null, 30), 30);
  assert.equal(parseContactDelay("30", 30), 30);
  assert.equal(parseContactDelay("50", 30), 50);
  assert.equal(parseContactDelay("100", 30), 100);
  assert.equal(parseContactDelay("60", 30), 30);
  assert.equal(parseContactDelay("nope", 30), 30);
});

function proxyFrame(): Float32Array {
  const frame = new Float32Array(64);
  frame[SNAPSHOT_STATE.position] = 1;
  frame[SNAPSHOT_STATE.position + 1] = 2;
  frame[SNAPSHOT_STATE.position + 2] = 3;
  frame[SNAPSHOT_STATE.rotation] = 0;
  frame[SNAPSHOT_STATE.rotation + 1] = 0.5;
  frame[SNAPSHOT_STATE.rotation + 2] = 0;
  frame[SNAPSHOT_STATE.rotation + 3] = 0.5;
  frame[SNAPSHOT_STATE.velocity] = 4;
  frame[SNAPSHOT_STATE.velocity + 1] = 5;
  frame[SNAPSHOT_STATE.velocity + 2] = 6;
  frame[SNAPSHOT_STATE.angularVelocity] = 0.5;
  frame[SNAPSHOT_STATE.angularVelocity + 1] = 0.25;
  frame[SNAPSHOT_STATE.angularVelocity + 2] = 0.75;
  return frame;
}

test("builds a proxy update from the rendered snapshot pose", () => {
  const update = buildRemoteProxyUpdate(2, proxyFrame(), true);
  assert.deepEqual(update, {
    slot: 2,
    position: [1, 2, 3],
    rotation: [0, 0.5, 0, 0.5],
    velocity: [4, 5, 6],
    angular_velocity: [0.5, 0.25, 0.75],
    fresh: true,
  });
  assert.equal(buildRemoteProxyUpdate(-1, proxyFrame(), true), null);
  assert.equal(buildRemoteProxyUpdate(1.5, proxyFrame(), true), null);
  assert.equal(buildRemoteProxyUpdate(1, null, true), null);
  assert.equal(buildRemoteProxyUpdate(1, proxyFrame().slice(0, 8), true), null);
});

test("rejects a proxy frame with a non-finite component", () => {
  const frame = proxyFrame();
  frame[SNAPSHOT_STATE.velocity + 2] = Number.NaN;
  assert.equal(buildRemoteProxyUpdate(1, frame, true), null);
});

test("stale remote freshness latches immediately and recovers after 500 ms", () => {
  const freshness = new RemoteFreshness();
  assert.equal(freshness.update(10, 0), true);
  assert.equal(freshness.update(REMOTE_STALE_MS + 1, 10), false);
  assert.equal(freshness.isFresh, false);

  // A single fresh sample is not enough: recovery needs a continuous window.
  assert.equal(freshness.update(10, 20), false);
  assert.equal(freshness.update(10, 20 + REMOTE_RECOVER_MS - 1), false);
  assert.equal(freshness.update(10, 20 + REMOTE_RECOVER_MS), true);
  assert.equal(freshness.isFresh, true);
});

test("a fresh sample during recovery does not restart the window", () => {
  const freshness = new RemoteFreshness();
  freshness.update(REMOTE_STALE_MS + 1, 0);
  freshness.update(10, 100);
  freshness.update(10, 300);
  assert.equal(freshness.update(10, 600), true);
});

test("a stale spike during recovery resets the recovery window", () => {
  const freshness = new RemoteFreshness();
  freshness.update(REMOTE_STALE_MS + 1, 0);
  freshness.update(10, 100);
  freshness.update(REMOTE_STALE_MS + 1, 400);
  assert.equal(freshness.update(10, 500), false);
  assert.equal(freshness.update(10, 999), false);
  assert.equal(freshness.update(10, 1000), true);
});
