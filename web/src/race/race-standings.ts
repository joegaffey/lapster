import type {
  PlayerInfo,
  RaceProgressInfo,
} from "../net/protocol.ts";
import {
  compareRaceOrder,
  raceTotalDistanceM,
} from "./race-director.ts";
import {
  formatRaceResultTime,
  type RaceResultRow,
} from "./race-results.ts";

export interface RaceStandingsInput {
  totalLaps: number;
  layoutLength: number;
  selfId: number;
  /** Room roster, used for names, grid slots, and spectator filtering. */
  players: PlayerInfo[];
  /** Latest relayed progress reports, including the local player's report. */
  progress: RaceProgressInfo[];
  /**
   * Each player's track distance at their first pre-start report. Grids behind
   * the start line report a distance near the end of the lap, so the offset is
   * needed to keep totals consistent with `RaceDirector`. Missing entries
   * fall back to zero.
   */
  gridOffsets?: ReadonlyMap<number, number>;
}

export interface RaceStandingCar {
  playerId: number;
  slot: number;
  name: string;
  isPlayer: boolean;
  lap: number;
  sector: number;
  progress: number;
  distanceM: number;
  totalDistanceM: number;
  started: boolean;
  finished: boolean;
  finishTime: number | null;
  bestLapTime: number | null;
  position: number;
  dnf: boolean;
}

function clamp(value: number, min: number, max: number, fallback: number): number {
  return Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback;
}

function lapDistanceM(report: RaceProgressInfo | undefined, layoutLength: number): number {
  if (!report) {
    return 0;
  }
  const reported = Number.isFinite(report.distance_m) ? Math.max(0, report.distance_m) : 0;
  if (reported > 0) {
    return reported;
  }
  const progress = clamp(report.progress, 0, 1, 0);
  return Math.max(0, layoutLength) * progress;
}

/**
 * Ranks the relayed race progress with the same ordering rules as
 * `RaceDirector`: finished cars by finish time then grid slot, unfinished cars
 * by total distance then grid slot. Spectators are never included, and a
 * racing roster player with no report is shown as a DNF.
 */
export function computeRaceStandings(input: RaceStandingsInput): RaceStandingCar[] {
  const byId = new Map<number, PlayerInfo>();
  for (const player of input.players) {
    byId.set(player.id, player);
  }
  const racing = input.players
    .filter((player) => !player.spectating)
    .sort((a, b) => a.slot - b.slot || a.id - b.id);
  const startRank = new Map<number, number>();
  racing.forEach((player, index) => startRank.set(player.id, index));

  const reports = new Map<number, RaceProgressInfo>();
  for (const report of input.progress) {
    const player = byId.get(report.player_id);
    if (player?.spectating) {
      continue;
    }
    reports.set(report.player_id, report);
  }

  const ids = new Set<number>([...racing.map((player) => player.id), ...reports.keys()]);
  const cars: RaceStandingCar[] = [];
  for (const id of ids) {
    const player = byId.get(id);
    const report = reports.get(id);
    const isPlayer = id === input.selfId;
    const finished = report?.finished === true && report.finish_time !== null;
    const lap = Math.max(1, report?.lap ?? 1);
    const distanceM = report ? Math.max(0, report.distance_m) : 0;
    const started = report?.started === true;
    cars.push({
      playerId: id,
      slot: player?.slot ?? Number.MAX_SAFE_INTEGER,
      name: player?.name || (isPlayer ? "You" : `Player ${id}`),
      isPlayer,
      lap,
      sector: Math.max(1, report?.sector ?? 1),
      progress: clamp(report?.progress ?? 0, 0, 1, 0),
      distanceM,
      totalDistanceM: raceTotalDistanceM({
        lap,
        distanceM: lapDistanceM(report, input.layoutLength),
        gridOffset: input.gridOffsets?.get(id) ?? 0,
        started,
        layoutLength: input.layoutLength,
      }),
      started,
      finished,
      finishTime: finished ? report.finish_time : null,
      bestLapTime: report?.best_lap_time ?? null,
      position: 0,
      dnf: !finished,
    });
  }

  cars.sort((a, b) =>
    compareRaceOrder(
      {
        finished: a.finished,
        finishTime: a.finishTime,
        totalDistanceM: a.totalDistanceM,
        startRank: startRank.get(a.playerId) ?? Number.MAX_SAFE_INTEGER,
      },
      {
        finished: b.finished,
        finishTime: b.finishTime,
        totalDistanceM: b.totalDistanceM,
        startRank: startRank.get(b.playerId) ?? Number.MAX_SAFE_INTEGER,
      },
    ),
  );
  cars.forEach((car, index) => {
    car.position = index + 1;
  });
  return cars;
}

export function standingsToResultRows(
  standings: RaceStandingCar[],
  totalLaps: number,
): RaceResultRow[] {
  const lapLimit = Math.max(1, Math.trunc(totalLaps));
  return standings.map((car) => {
    const time = car.finished ? car.finishTime : null;
    return {
      position: car.position,
      name: car.name,
      laps: Math.min(Math.max(1, car.lap), lapLimit),
      time,
      timeText: formatRaceResultTime(time),
      isPlayer: car.isPlayer,
    };
  });
}
