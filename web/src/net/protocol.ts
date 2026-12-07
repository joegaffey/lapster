export const NET_STATE_FLOATS = 64;
export const DEFAULT_RACE_LAPS = 5;
export const MIN_RACE_LAPS = 1;
export const MAX_RACE_LAPS = 10;
export const RACE_COUNTDOWN_MS = 5000;
export const DEFAULT_ROOM_MODE = "free";

export type RoomMode = "free" | "race";

export interface PlayerInfo {
  id: number;
  slot: number;
  name: string;
  ready: boolean;
  spectating: boolean;
}

export interface StateInfo {
  player_id: number;
  seq: number;
  tick: number;
  state: number[];
}

export type RacePhase = "lobby" | "countdown" | "running" | "finished";
export type RaceFinishReason = "finished" | "quit";

export interface RaceProgressInfo {
  player_id: number;
  lap: number;
  sector: number;
  progress: number;
  distance_m: number;
  started: boolean;
  finished: boolean;
  finish_time: number | null;
  best_lap_time: number | null;
}

export interface RaceSnapshot {
  phase: RacePhase;
  race_id: number;
  countdown_ms: number;
  progress: RaceProgressInfo[];
}

export interface WelcomeMessage {
  type: "welcome";
  player_id: number;
  slot: number;
  room: string;
  car: string;
  track: string;
  mode: RoomMode;
  laps: number;
  max_players: number;
  players: PlayerInfo[];
  states: StateInfo[];
  race: RaceSnapshot;
}

export interface RosterMessage {
  type: "roster";
  players: PlayerInfo[];
}

export interface StateMessage {
  type: "state";
  player_id: number;
  seq: number;
  tick: number;
  state: number[];
}

export interface RaceStartMessage {
  type: "race_start";
  race_id: number;
  laps: number;
  countdown_ms: number;
}

export interface RaceProgressMessage {
  type: "race_progress";
  race_id: number;
  progress: RaceProgressInfo;
}

export interface RaceQuitVoteMessage {
  type: "race_quit_vote";
  player_id: number;
  votes: number;
  total: number;
}

export interface RaceFinishedMessage {
  type: "race_finished";
  race_id: number;
  reason: RaceFinishReason;
  progress: RaceProgressInfo[];
}

export interface PlayerLeftMessage {
  type: "player_left";
  player_id: number;
}

export interface ErrorMessage {
  type: "error";
  message: string;
}

export interface PongMessage {
  type: "pong";
}

export type ServerMessage =
  | WelcomeMessage
  | RosterMessage
  | StateMessage
  | RaceStartMessage
  | RaceProgressMessage
  | RaceQuitVoteMessage
  | RaceFinishedMessage
  | PlayerLeftMessage
  | ErrorMessage
  | PongMessage;

export interface JoinMessage {
  type: "join";
  room: string;
  password: string;
  name: string;
  car: string;
  track: string;
  mode: RoomMode;
  laps: number;
}

export interface StateClientMessage {
  type: "state";
  seq: number;
  tick: number;
  state: number[];
}

export interface ReadyMessage {
  type: "ready";
  ready: boolean;
}

export interface RaceProgressClientMessage {
  type: "race_progress";
  race_id: number;
  lap: number;
  sector: number;
  progress: number;
  distance_m: number;
  started: boolean;
  finished: boolean;
  finish_time: number | null;
  best_lap_time: number | null;
}

export interface RaceQuitVoteClientMessage {
  type: "race_quit_vote";
  race_id: number;
  vote: boolean;
}

export type ClientMessage =
  | JoinMessage
  | StateClientMessage
  | ReadyMessage
  | RaceProgressClientMessage
  | RaceQuitVoteClientMessage
  | { type: "ping" };

export function validState(state: number[]): boolean {
  return state.length === NET_STATE_FLOATS && state.every(Number.isFinite);
}

export function validLaps(laps: number): boolean {
  return Number.isInteger(laps) && laps >= MIN_RACE_LAPS && laps <= MAX_RACE_LAPS;
}

export function validRaceProgress(progress: RaceProgressInfo): boolean {
  return (
    Number.isInteger(progress.lap) &&
    progress.lap >= 1 &&
    Number.isInteger(progress.sector) &&
    progress.sector >= 1 &&
    Number.isFinite(progress.progress) &&
    progress.progress >= 0 &&
    progress.progress <= 1 &&
    Number.isFinite(progress.distance_m) &&
    progress.distance_m >= 0 &&
    (progress.finish_time === null ||
      (Number.isFinite(progress.finish_time) && progress.finish_time >= 0)) &&
    (progress.best_lap_time === null ||
      (Number.isFinite(progress.best_lap_time) && progress.best_lap_time >= 0)) &&
    (!progress.finished || progress.finish_time !== null)
  );
}

export function parseServerMessage(raw: string): ServerMessage | null {
  let message: unknown;
  try {
    message = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!message || typeof message !== "object" || !("type" in message)) {
    return null;
  }
  const type = (message as { type?: unknown }).type;
  switch (type) {
    case "welcome":
    case "roster":
    case "state":
    case "race_start":
    case "race_progress":
    case "race_quit_vote":
    case "race_finished":
    case "player_left":
    case "error":
    case "pong":
      return message as ServerMessage;
    default:
      return null;
  }
}
