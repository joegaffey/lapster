/**
 * Multiplayer contact-proxy plumbing.
 *
 * `proxy` (the multiplayer default) makes remote cars collidable kinematic
 * proxies in the physics worker. The hidden `?contact=observe` flag is the
 * rollback: remote cars are rendered and audible, but have no physical
 * response.
 *
 * The same interpolated remote pose that is drawn is sent to the worker, so
 * contact is resolved against what the local driver sees. The worker projects
 * that pose between updates and resolves every fixed tick. Staleness is owned
 * here: the worker is told `fresh: false` at 250 ms, and the visual ghost
 * recovers only after 500 ms of fresh data to avoid flicker.
 */
import { SNAPSHOT_STATE } from "../types/asset-layout.ts";

export type ContactMode = "observe" | "proxy";

/** Newest remote pose age before the car stops colliding and becomes a ghost. */
export const REMOTE_STALE_MS = 250;
/** Continuous fresh window required to recover from ghost state. */
export const REMOTE_RECOVER_MS = 500;

/**
 * Hidden `?contact=` parser. Only the exact string `observe` selects the
 * rollback; everything else (including null) keeps the multiplayer default
 * `proxy`.
 */
export function parseContactMode(value: string | null): ContactMode {
  return value === "observe" ? "observe" : "proxy";
}

/** Delays tried by `?contactDelay`; the product default is 30 ms. */
export const CONTACT_DELAY_OPTIONS_MS = [30, 50, 100] as const;

export function parseContactDelay(
  value: string | null,
  fallback: number,
): number {
  if (value === null) {
    return fallback;
  }
  const parsed = Number(value);
  return CONTACT_DELAY_OPTIONS_MS.includes(parsed as (typeof CONTACT_DELAY_OPTIONS_MS)[number])
    ? parsed
    : fallback;
}

/** One remote pose sent to the worker. `angular_velocity` is world-space. */
export interface RemoteProxyUpdate {
  slot: number;
  position: [number, number, number];
  rotation: [number, number, number, number];
  velocity: [number, number, number];
  angular_velocity: [number, number, number];
  fresh: boolean;
}

function finiteAt(frame: ArrayLike<number>, index: number): boolean {
  return index >= 0 && index < frame.length && Number.isFinite(frame[index]);
}

/**
 * Builds a proxy update from the rendered 64-float snapshot frame.
 * Returns null for a short or non-finite frame, so a malformed snapshot can
 * never turn into a contact.
 */
export function buildRemoteProxyUpdate(
  slot: number,
  frame: ArrayLike<number> | null,
  fresh: boolean,
): RemoteProxyUpdate | null {
  if (!frame || !Number.isInteger(slot) || slot < 0) {
    return null;
  }
  const position = SNAPSHOT_STATE.position;
  const rotation = SNAPSHOT_STATE.rotation;
  const velocity = SNAPSHOT_STATE.velocity;
  const angular = SNAPSHOT_STATE.angularVelocity;
  const indexes = [position, position + 1, position + 2, rotation, rotation + 1, rotation + 2, rotation + 3, velocity, velocity + 1, velocity + 2, angular, angular + 1, angular + 2];
  if (indexes.some((index) => !finiteAt(frame, index))) {
    return null;
  }
  return {
    slot,
    position: [frame[position], frame[position + 1], frame[position + 2]],
    rotation: [
      frame[rotation],
      frame[rotation + 1],
      frame[rotation + 2],
      frame[rotation + 3],
    ],
    velocity: [frame[velocity], frame[velocity + 1], frame[velocity + 2]],
    angular_velocity: [frame[angular], frame[angular + 1], frame[angular + 2]],
    fresh,
  };
}

/**
 * Per-remote stale/fresh state machine with hysteresis.
 *
 * `update(ageMs, nowMs)` returns true when the remote may collide and render
 * solid. Age above [`REMOTE_STALE_MS`] latches stale immediately; recovery
 * needs [`REMOTE_RECOVER_MS`] of successive in-threshold samples.
 */
export class RemoteFreshness {
  private stale = false;
  private freshSinceMs: number | null = null;

  get isFresh(): boolean {
    return !this.stale;
  }

  reset(): void {
    this.stale = false;
    this.freshSinceMs = null;
  }

  update(ageMs: number, nowMs: number): boolean {
    if (!Number.isFinite(ageMs) || ageMs > REMOTE_STALE_MS) {
      this.stale = true;
      this.freshSinceMs = null;
      return false;
    }
    if (!this.stale) {
      return true;
    }
    if (this.freshSinceMs === null) {
      this.freshSinceMs = nowMs;
    }
    if (nowMs - this.freshSinceMs >= REMOTE_RECOVER_MS) {
      this.stale = false;
      this.freshSinceMs = null;
      return true;
    }
    return false;
  }
}
