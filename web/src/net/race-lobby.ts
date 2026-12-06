import type { PlayerInfo, RacePhase } from "./protocol.ts";

export interface LobbyRow {
  playerId: number;
  slot: number;
  name: string;
  ready: boolean;
  spectating: boolean;
  isSelf: boolean;
  racing: boolean;
}

/** Stable roster rows for the multiplayer pre-race overlay. */
export function lobbyRows(players: PlayerInfo[], selfId: number): LobbyRow[] {
  return [...players]
    .sort((a, b) => a.slot - b.slot || a.id - b.id)
    .map((player) => ({
      playerId: player.id,
      slot: player.slot,
      name: player.name,
      ready: player.ready,
      spectating: player.spectating,
      isSelf: player.id === selfId,
      racing: !player.spectating,
    }));
}

export function racingPlayerCount(players: PlayerInfo[]): number {
  return players.filter((player) => !player.spectating).length;
}

/**
 * Whether a remote player is part of the race field. Spectators never receive
 * state buffers, never render as cars, and never become contact proxies.
 */
export function isRacingRemote<T extends { spectating: boolean }>(
  remote: T | undefined,
): remote is T {
  return remote !== undefined && !remote.spectating;
}

/**
 * Whether the local player may toggle ready right now.
 *
 * Readiness is locked while a race is counting down or running. A spectator
 * must wait for `race_finished` before readying for the next race.
 */
export function canToggleReady(
  self: PlayerInfo | undefined,
  phase: RacePhase,
  locked: boolean,
): boolean {
  if (!self || locked) {
    return false;
  }
  if (phase === "countdown" || phase === "running") {
    return false;
  }
  if (self.spectating && phase !== "finished") {
    return false;
  }
  return true;
}

/** Next ready value to send, or null when toggling is not allowed. */
export function nextReadyValue(
  self: PlayerInfo | undefined,
  phase: RacePhase,
  locked: boolean,
): boolean | null {
  if (!canToggleReady(self, phase, locked)) {
    return null;
  }
  return !self!.ready;
}
