import type { Layout } from "../contracts/race.ts";
import type { RaceStateView } from "../contracts/race-state.ts";

export interface RaceCarState {
  slot: number;
  isPlayer: boolean;
  lap: number;
  sector: number;
  progress: number;
  distanceM: number;
  started: boolean;
  lastLapTime: number | null;
  bestLapTime: number | null;
  finished: boolean;
  finishTime: number | null;
}

export interface RaceStanding extends RaceCarState {
  position: number;
  totalDistanceM: number;
}

export interface RaceView {
  totalLaps: number;
  elapsed: number;
  cars: RaceStanding[];
  playerPosition: number;
  playerFinished: boolean;
}

export interface RaceDirectorOptions {
  totalLaps: number;
  layoutLength: number;
  aiSlots?: number[];
  /**
   * Car slots in grid order. Used only to break ties between unfinished cars
   * with equal distance (and finished cars with equal time), so a car starting
   * further back shows its true grid position before movement. Defaults to
   * `[player, ...aiSlots]`.
   */
  startOrder?: number[];
  now?: () => number;
}

interface InternalCar extends RaceCarState {
  finished: boolean;
  finishTime: number | null;
  gridOffset: number | null;
}

const PLAYER_SLOT = 0;

export interface RaceOrderKeys {
  finished: boolean;
  finishTime: number | null;
  totalDistanceM: number;
  startRank: number;
}

/**
 * Shared ordering rule for race standings. Finished cars rank by finish time,
 * then grid order; unfinished cars rank by distance covered, then grid order.
 * Both the local AI race director and the multiplayer shared standings use
 * this so every client sees the same order.
 */
export function compareRaceOrder(a: RaceOrderKeys, b: RaceOrderKeys): number {
  if (a.finished && b.finished) {
    const timeA = a.finishTime ?? Number.POSITIVE_INFINITY;
    const timeB = b.finishTime ?? Number.POSITIVE_INFINITY;
    return timeA - timeB || a.startRank - b.startRank;
  }
  if (a.finished) {
    return -1;
  }
  if (b.finished) {
    return 1;
  }
  return b.totalDistanceM - a.totalDistanceM || a.startRank - b.startRank;
}

/** Total centreline length of a race layout in metres. */
export function raceLayoutLength(layout: Layout): number {
  const points = layout.points;
  if (!Array.isArray(points) || points.length < 2) {
    return 0;
  }
  const segments = layout.closed ? points.length : points.length - 1;
  let total = 0;
  for (let index = 0; index < segments; index += 1) {
    const start = points[index];
    const end = points[(index + 1) % points.length];
    const dx = end[0] - start[0];
    const dy = end[1] - start[1];
    const dz = end[2] - start[2];
    total += Math.hypot(dx, dy, dz);
  }
  return total;
}

function initialCar(slot: number, isPlayer: boolean): InternalCar {
  return {
    slot,
    isPlayer,
    lap: 1,
    sector: 1,
    progress: 0,
    distanceM: 0,
    started: false,
    lastLapTime: null,
    bestLapTime: null,
    finished: false,
    finishTime: null,
    gridOffset: null,
  };
}

export interface RaceTotalDistanceInput {
  /** Current lap, 1-based. */
  lap: number;
  /** Distance travelled within the current lap, in metres. */
  distanceM: number;
  /** Track distance at the car's first observed grid position. */
  gridOffset: number | null | undefined;
  /** Whether the car has crossed the start line for this race. */
  started: boolean;
  layoutLength: number;
}

/**
 * Total race distance covered, shared by the local AI race director and the
 * multiplayer shared standings.
 *
 * A grid behind the start line (offset past half the lap) has not covered any
 * race distance until it crosses the line; a grid ahead of the line starts at
 * a negative offset, so both produce the same zero-based total at GO. The
 * result is clamped at zero.
 */
export function raceTotalDistanceM(input: RaceTotalDistanceInput): number {
  const layoutLength = Math.max(0, input.layoutLength);
  const completedLaps = Math.max(0, input.lap - 1);
  const offset = input.gridOffset ?? 0;
  const behindStartLine = offset > layoutLength / 2;
  let total: number;
  if (behindStartLine) {
    if (!input.started) {
      return 0;
    }
    total =
      layoutLength -
      offset +
      completedLaps * layoutLength +
      input.distanceM;
  } else {
    total =
      completedLaps * layoutLength + input.distanceM - offset;
  }
  return Math.max(0, total);
}

/**
 * Pure race standings model built from the local player's and AI cars'
 * `RaceState` views.
 *
 * Time is injected through `now` so tests and callers can sample it
 * deterministically. Call `start()` at GO; positions are available before the
 * start so the HUD can show the current field.
 */
export class RaceDirector {
  readonly totalLaps: number;
  readonly layoutLength: number;

  private readonly now: () => number;
  private readonly aiSlots: number[];
  private readonly startOrder: number[];
  private readonly cars = new Map<number, InternalCar>();
  private startTime: number | null = null;
  private paused = false;
  private pauseStart: number | null = null;

  constructor(options: RaceDirectorOptions) {
    this.totalLaps = Math.max(1, Math.trunc(options.totalLaps));
    this.layoutLength = Math.max(0, options.layoutLength);
    this.now = options.now ?? (() => performance.now());
    this.aiSlots = [...(options.aiSlots ?? [1, 2, 3])];
    this.startOrder = options.startOrder
      ? [...options.startOrder]
      : [
          PLAYER_SLOT,
          ...this.aiSlots.filter((slot) => slot !== PLAYER_SLOT),
        ];
    this.reset();
  }

  /** Starts the race clock. Calling again keeps the first start time. */
  start(now: number = this.now()): void {
    if (this.startTime === null) {
      this.startTime = now;
      if (this.paused) {
        this.pauseStart = now;
      }
    }
  }

  /** Freezes the race clock at `now` until resume() is called. */
  pause(now: number = this.now()): void {
    if (this.paused) {
      return;
    }
    this.paused = true;
    this.pauseStart = now;
  }

  /** Resumes a paused race clock, excluding the paused interval. */
  resume(now: number = this.now()): void {
    if (!this.paused) {
      return;
    }
    this.paused = false;
    if (this.startTime !== null && this.pauseStart !== null) {
      this.startTime += Math.max(0, now - this.pauseStart);
    }
    this.pauseStart = null;
  }

  get isPaused(): boolean {
    return this.paused;
  }

  /** Clears lap progress, finish records, and the race clock. */
  reset(): void {
    this.startTime = null;
    this.paused = false;
    this.pauseStart = null;
    this.cars.clear();
    this.cars.set(PLAYER_SLOT, initialCar(PLAYER_SLOT, true));
    for (const slot of this.aiSlots) {
      if (slot === PLAYER_SLOT) {
        continue;
      }
      this.cars.set(slot, initialCar(slot, false));
    }
  }

  get started(): boolean {
    return this.startTime !== null;
  }

  elapsedSeconds(now: number = this.now()): number {
    if (this.startTime === null) {
      return 0;
    }
    const effectiveNow =
      this.paused && this.pauseStart !== null ? this.pauseStart : now;
    return Math.max(0, (effectiveNow - this.startTime) / 1000);
  }

  updatePlayer(view: RaceStateView, now: number = this.now()): void {
    this.updateCar(PLAYER_SLOT, view, now);
  }

  updateAi(slot: number, view: RaceStateView, now: number = this.now()): void {
    if (slot === PLAYER_SLOT || slot < 0) {
      return;
    }
    this.updateCar(slot, view, now);
  }

  view(now: number = this.now()): RaceView {
    const standings = [...this.cars.values()].map((car) =>
      this.standing(car),
    );
    standings.sort((a, b) => this.compareStandings(a, b));
    standings.forEach((car, index) => {
      car.position = index + 1;
    });
    const player = standings.find((car) => car.isPlayer);
    return {
      totalLaps: this.totalLaps,
      elapsed: this.elapsedSeconds(now),
      cars: standings,
      playerPosition: player?.position ?? 1,
      playerFinished: player?.finished ?? false,
    };
  }

  private updateCar(
    slot: number,
    view: RaceStateView,
    now: number,
  ): void {
    if (!view.available) {
      return;
    }
    let car = this.cars.get(slot);
    if (!car) {
      car = initialCar(slot, slot === PLAYER_SLOT);
      this.cars.set(slot, car);
    }
    car.lap = view.lap;
    car.sector = view.sector;
    car.progress = view.progress;
    car.distanceM = view.distance_m;
    car.lastLapTime = view.last_lap_time;
    car.bestLapTime = view.best_lap_time;
    car.started = view.started;
    if (car.gridOffset === null) {
      car.gridOffset = view.distance_m;
    }
    if (!car.finished && view.lap > this.totalLaps) {
      car.finished = true;
      car.finishTime = this.elapsedSeconds(now);
    }
  }

  private standing(car: InternalCar): RaceStanding {
    return {
      ...car,
      position: 0,
      totalDistanceM: this.totalDistance(car),
    };
  }

  /** Rank of a car in the configured grid order; unknown slots sort last. */
  private startRank(slot: number): number {
    const index = this.startOrder.indexOf(slot);
    return index >= 0 ? index : this.startOrder.length + slot;
  }

  private compareStandings(a: RaceStanding, b: RaceStanding): number {
    return compareRaceOrder(
      {
        finished: a.finished,
        finishTime: a.finishTime,
        totalDistanceM: a.totalDistanceM,
        startRank: this.startRank(a.slot),
      },
      {
        finished: b.finished,
        finishTime: b.finishTime,
        totalDistanceM: b.totalDistanceM,
        startRank: this.startRank(b.slot),
      },
    );
  }

  private totalDistance(car: InternalCar): number {
    return raceTotalDistanceM({
      lap: car.lap,
      distanceM: car.distanceM,
      gridOffset: car.gridOffset,
      started: car.started,
      layoutLength: this.layoutLength,
    });
  }
}
