import { loadRelayUrl } from "./room.ts";
import {
  DEFAULT_RACE_LAPS,
  DEFAULT_ROOM_MODE,
  parseServerMessage,
  type ClientMessage,
  type JoinMessage,
  type PlayerInfo,
  type RaceFinishedMessage,
  type RaceProgressClientMessage,
  type RaceProgressInfo,
  type RaceProgressMessage,
  type RaceQuitVoteClientMessage,
  type RaceQuitVoteMessage,
  type RaceSnapshot,
  type RaceStartMessage,
  type ReadyMessage,
  type RoomMode,
  type ServerMessage,
  type StateMessage,
  type WelcomeMessage,
} from "./protocol.ts";

export interface RelayOptions {
  room: string;
  password: string;
  name: string;
  car: string;
  track: string;
  laps?: number;
  mode?: RoomMode;
  url?: string;
}

export function joinMessage(options: RelayOptions): JoinMessage {
  return {
    type: "join",
    room: options.room,
    password: options.password,
    name: options.name,
    car: options.car,
    track: options.track,
    mode: options.mode ?? DEFAULT_ROOM_MODE,
    laps: options.laps ?? DEFAULT_RACE_LAPS,
  };
}

export function readyMessage(ready: boolean): ReadyMessage {
  return { type: "ready", ready };
}

export function raceProgressMessage(
  raceId: number,
  progress: RaceProgressInfo,
): RaceProgressClientMessage {
  return {
    type: "race_progress",
    race_id: raceId,
    lap: progress.lap,
    sector: progress.sector,
    progress: progress.progress,
    distance_m: progress.distance_m,
    started: progress.started,
    finished: progress.finished,
    finish_time: progress.finish_time,
    best_lap_time: progress.best_lap_time,
  };
}

export function raceQuitVoteMessage(
  raceId: number,
  vote: boolean,
): RaceQuitVoteClientMessage {
  return { type: "race_quit_vote", race_id: raceId, vote };
}

export class RelayClient {
  playerId = 0;
  slot = 0;
  room = "";
  laps = DEFAULT_RACE_LAPS;
  mode: RoomMode = DEFAULT_ROOM_MODE;
  maxPlayers = 4;
  players: PlayerInfo[] = [];
  race: RaceSnapshot | null = null;
  onRoster: ((players: PlayerInfo[]) => void) | null = null;
  onState: ((message: StateMessage) => void) | null = null;
  onPlayerLeft: ((playerId: number) => void) | null = null;
  onRaceStart: ((message: RaceStartMessage) => void) | null = null;
  onRaceProgress: ((message: RaceProgressMessage) => void) | null = null;
  onRaceQuitVote: ((message: RaceQuitVoteMessage) => void) | null = null;
  onRaceFinished: ((message: RaceFinishedMessage) => void) | null = null;
  onError: ((message: string) => void) | null = null;
  onClose: ((event: CloseEvent) => void) | null = null;

  private readonly socket: WebSocket;
  private welcomeResolve: ((welcome: WelcomeMessage) => void) | null = null;
  private welcomeReject: ((error: Error) => void) | null = null;
  private welcomeTimer: ReturnType<typeof setTimeout> | null = null;
  private intentionalClose = false;

  constructor(options: RelayOptions) {
    this.socket = new WebSocket(options.url ?? resolveRelayUrl());
    this.socket.onopen = () => {
      this.socket.send(JSON.stringify(joinMessage(options)));
    };
    this.socket.onmessage = (event) => this.handleMessage(event.data);
    this.socket.onerror = () => {
      this.fail(new Error("relay connection failed"));
    };
    this.socket.onclose = (event) => {
      this.fail(new Error("relay connection closed"));
      if (!this.intentionalClose) {
        this.onClose?.(event);
      }
    };
  }

  connect(): Promise<WelcomeMessage> {
    return new Promise((resolve, reject) => {
      this.welcomeResolve = resolve;
      this.welcomeReject = reject;
      this.welcomeTimer = setTimeout(() => {
        this.fail(new Error("relay join timed out"));
        this.close();
      }, 10_000);
    });
  }

  sendState(seq: number, tick: number, state: ArrayLike<number>): void {
    if (this.socket.readyState !== WebSocket.OPEN) {
      return;
    }
    this.socket.send(
      JSON.stringify({
        type: "state",
        seq,
        tick,
        state: Array.from(state, (value) => (Number.isFinite(value) ? value : 0)),
      }),
    );
  }

  sendReady(ready: boolean): void {
    this.send(readyMessage(ready));
  }

  sendRaceProgress(raceId: number, progress: RaceProgressInfo): void {
    this.send(raceProgressMessage(raceId, progress));
  }

  sendRaceQuitVote(raceId: number, vote: boolean): void {
    this.send(raceQuitVoteMessage(raceId, vote));
  }

  sendPing(): void {
    this.send({ type: "ping" });
  }

  private send(message: ClientMessage): void {
    if (this.socket.readyState === WebSocket.OPEN) {
      this.socket.send(JSON.stringify(message));
    }
  }

  close(): void {
    this.intentionalClose = true;
    if (this.welcomeTimer !== null) {
      clearTimeout(this.welcomeTimer);
      this.welcomeTimer = null;
    }
    this.socket.close();
  }

  private handleMessage(data: unknown): void {
    if (typeof data !== "string") {
      return;
    }
    const message = parseServerMessage(data);
    if (!message) {
      return;
    }
    switch (message.type) {
      case "welcome":
        this.playerId = message.player_id;
        this.slot = message.slot;
        this.room = message.room;
        this.laps = message.laps;
        this.mode = message.mode ?? DEFAULT_ROOM_MODE;
        this.race = message.race;
        this.maxPlayers = message.max_players;
        this.players = message.players;
        if (this.welcomeTimer !== null) {
          clearTimeout(this.welcomeTimer);
          this.welcomeTimer = null;
        }
        this.welcomeResolve?.(message);
        this.welcomeResolve = null;
        this.welcomeReject = null;
        this.onRoster?.(message.players);
        break;
      case "roster":
        this.players = message.players;
        this.onRoster?.(message.players);
        break;
      case "state":
        this.onState?.(message);
        break;
      case "race_start":
        this.onRaceStart?.(message);
        break;
      case "race_progress":
        this.onRaceProgress?.(message);
        break;
      case "race_quit_vote":
        this.onRaceQuitVote?.(message);
        break;
      case "race_finished":
        this.onRaceFinished?.(message);
        break;
      case "player_left":
        this.onPlayerLeft?.(message.player_id);
        break;
      case "error":
        this.fail(new Error(message.message));
        break;
      case "pong":
        break;
    }
  }

  private fail(error: Error): void {
    if (this.welcomeReject) {
      if (this.welcomeTimer !== null) {
        clearTimeout(this.welcomeTimer);
        this.welcomeTimer = null;
      }
      this.welcomeReject(error);
      this.welcomeReject = null;
      this.welcomeResolve = null;
      return;
    }
    this.onError?.(error.message);
  }
}

export function resolveRelayUrl(
  href: string | undefined = globalThis.location?.href,
): string {
  const base = new URL(href ?? "http://127.0.0.1/");
  const override = base.searchParams.get("ws") || loadRelayUrl();
  const url = new URL(override || "/ws", base);
  if (url.protocol === "http:") {
    url.protocol = "ws:";
  } else if (url.protocol === "https:") {
    url.protocol = "wss:";
  }
  return url.toString();
}

export type { ServerMessage, StateMessage, WelcomeMessage };
