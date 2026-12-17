import test from "node:test";
import assert from "node:assert/strict";

import {
  RaceDirector,
  raceLayoutLength,
  raceTotalDistanceM,
} from "../src/race/race-director.ts";
import type { RaceState } from "../src/contracts/race-state.ts";
import type { Layout } from "../src/contracts/race.ts";

function state(overrides: Partial<RaceState> = {}): RaceState {
  return {
    lap: 1,
    sector: 1,
    progress: 0,
    distance_m: 0,
    wrong_way: false,
    started: true,
    current_lap_time: 0,
    last_lap_time: null,
    best_lap_time: null,
    ...overrides,
  };
}

function gridState(overrides: Partial<RaceState> = {}): RaceState {
  return state({ started: false, ...overrides });
}

function director(totalLaps = 3, aiSlots = [1, 2, 3], now = () => 0) {
  return new RaceDirector({
    totalLaps,
    layoutLength: 100,
    aiSlots,
    now,
  });
}

function placeOnGrid(race: RaceDirector, distance = 0): void {
  race.updatePlayer({ available: true, ...gridState({ distance_m: distance }) });
  for (const slot of [1, 2, 3]) {
    race.updateAi(slot, {
      available: true,
      ...gridState({ distance_m: distance }),
    });
  }
}

test("orders unfinished cars by total distance including completed laps", () => {
  const race = director();
  placeOnGrid(race);
  race.updatePlayer({ available: true, ...state({ lap: 1, distance_m: 10 }) });
  race.updateAi(1, { available: true, ...state({ lap: 2, distance_m: 5 }) });
  race.updateAi(2, { available: true, ...state({ lap: 1, distance_m: 30 }) });
  race.updateAi(3, { available: true, ...state({ lap: 1, distance_m: 20 }) });

  const view = race.view();
  assert.deepEqual(
    view.cars.map((car) => car.slot),
    [1, 2, 3, 0],
  );
  assert.deepEqual(
    view.cars.map((car) => car.totalDistanceM),
    [105, 30, 20, 10],
  );
  assert.equal(view.playerPosition, 4);
});

test("grid states rank by slot before movement", () => {
  const race = director();
  race.updatePlayer({
    available: true,
    ...gridState({ distance_m: 95 }),
  });
  race.updateAi(1, { available: true, ...gridState({ distance_m: 90 }) });
  race.updateAi(2, { available: true, ...gridState({ distance_m: 85 }) });
  race.updateAi(3, { available: true, ...gridState({ distance_m: 80 }) });

  const view = race.view();
  assert.deepEqual(
    view.cars.map((car) => car.slot),
    [0, 1, 2, 3],
  );
  assert.deepEqual(
    view.cars.map((car) => car.totalDistanceM),
    [0, 0, 0, 0],
  );
});

test("start order breaks equal-distance grid ties", () => {
  const race = new RaceDirector({
    totalLaps: 3,
    layoutLength: 100,
    aiSlots: [1, 2, 3],
    startOrder: [1, 2, 3, 0],
    now: () => 0,
  });
  placeOnGrid(race);

  const view = race.view();
  assert.deepEqual(
    view.cars.map((car) => car.slot),
    [1, 2, 3, 0],
  );
  assert.deepEqual(
    view.cars.map((car) => car.totalDistanceM),
    [0, 0, 0, 0],
  );
  assert.equal(view.playerPosition, 4);

  const defaultRace = director();
  placeOnGrid(defaultRace);
  const defaultView = defaultRace.view();
  assert.deepEqual(
    defaultView.cars.map((car) => car.slot),
    [0, 1, 2, 3],
  );
  assert.equal(defaultView.playerPosition, 1);
});

test("a car behind the line gains distance after the start crossing", () => {
  const race = director();
  race.updatePlayer({
    available: true,
    ...gridState({ distance_m: 95 }),
  });
  assert.equal(race.view().cars[0].totalDistanceM, 0);

  race.updatePlayer({
    available: true,
    ...state({ lap: 1, distance_m: 2, started: true }),
  });
  const distance = race.view().cars[0].totalDistanceM;
  assert.ok(distance > 0, `expected positive distance, got ${distance}`);
  assert.ok(distance < 20, `expected a small distance, got ${distance}`);
});

test("an ahead-of-line grid car starts at zero relative distance", () => {
  const race = director();
  race.updatePlayer({
    available: true,
    ...gridState({ distance_m: 20 }),
  });
  assert.equal(race.view().cars[0].totalDistanceM, 0);

  race.updatePlayer({
    available: true,
    ...state({ lap: 1, distance_m: 25, started: true }),
  });
  assert.equal(race.view().cars[0].totalDistanceM, 5);
});

test("completed laps continue monotonically", () => {
  const race = director(3, []);
  const samples = [
    gridState({ distance_m: 95 }),
    state({ lap: 1, distance_m: 2 }),
    state({ lap: 1, distance_m: 50 }),
    state({ lap: 2, distance_m: 2 }),
    state({ lap: 2, distance_m: 50 }),
    state({ lap: 3, distance_m: 2 }),
  ];
  let previous = -1;
  for (const sample of samples) {
    race.updatePlayer({ available: true, ...sample });
    const distance = race.view().cars[0].totalDistanceM;
    assert.ok(
      distance > previous,
      `expected distance ${distance} to exceed ${previous}`,
    );
    previous = distance;
  }
});

test("finished cars sort ahead of unfinished cars by finish time", () => {
  let clock = 0;
  const race = director(2, [1, 2, 3], () => clock);
  placeOnGrid(race);
  race.start(0);
  clock = 50_000;
  race.updateAi(1, { available: true, ...state({ lap: 2, distance_m: 90 }) });
  clock = 60_000;
  race.updateAi(2, { available: true, ...state({ lap: 3, distance_m: 5 }) }, 60_000);
  clock = 70_000;
  race.updatePlayer(
    { available: true, ...state({ lap: 3, distance_m: 10 }) },
    70_000,
  );
  clock = 80_000;
  race.updateAi(3, { available: true, ...state({ lap: 3, distance_m: 90 }) }, 80_000);

  const view = race.view();
  assert.deepEqual(
    view.cars.map((car) => car.slot),
    [2, 0, 3, 1],
  );
  assert.deepEqual(
    view.cars.map((car) => car.finishTime),
    [60, 70, 80, null],
  );
  assert.equal(view.playerFinished, true);
  assert.equal(view.playerPosition, 2);
  assert.equal(view.elapsed, 80);
});

test("records finish once and keeps the first observed finish time", () => {
  const race = director(1, [], () => 0);
  race.updatePlayer({ available: true, ...gridState() }, 1_000);
  race.start(1_000);
  race.updatePlayer({ available: true, ...state({ lap: 2, distance_m: 0 }) }, 4_000);
  race.updatePlayer({ available: true, ...state({ lap: 3, distance_m: 5 }) }, 9_000);

  const view = race.view(10_000);
  const player = view.cars[0];
  assert.equal(player.finished, true);
  assert.equal(player.finishTime, 3);
  assert.equal(view.playerFinished, true);
});

test("ignores unavailable states and keeps the field size", () => {
  const race = director(3, [1, 2, 3]);
  race.updatePlayer({ available: true, ...state() });
  race.updateAi(1, { available: false });

  const view = race.view();
  assert.equal(view.cars.length, 4);
  assert.equal(view.playerPosition, 1);
  assert.equal(view.cars.filter((car) => car.finished).length, 0);
});

test("pause freezes the race clock and finish times until resume", () => {
  let clock = 0;
  const race = director(2, [1], () => clock);
  placeOnGrid(race);
  race.start(0);
  clock = 10_000;
  race.updatePlayer({ available: true, ...state({ lap: 2, distance_m: 40 }) }, 10_000);
  race.pause();
  assert.equal(race.isPaused, true);
  clock = 50_000;
  assert.equal(race.view().elapsed, 10);
  race.resume();
  assert.equal(race.isPaused, false);
  assert.equal(race.view().elapsed, 10);
  clock = 60_000;
  assert.equal(race.view().elapsed, 20);
  race.updatePlayer({ available: true, ...state({ lap: 3, distance_m: 0 }) }, 60_000);
  assert.equal(race.view().cars[0].finishTime, 20);

  let beforeStart = 0;
  const gridRace = director(1, [], () => beforeStart);
  gridRace.pause();
  beforeStart = 5_000;
  gridRace.start();
  beforeStart = 8_000;
  assert.equal(gridRace.view().elapsed, 0);
  gridRace.resume();
  beforeStart = 11_000;
  assert.equal(gridRace.view().elapsed, 3);
});

test("reset clears progress and the race clock", () => {
  let clock = 0;
  const race = director(2, [1, 2], () => clock);
  placeOnGrid(race);
  race.start(0);
  clock = 5_000;
  race.updatePlayer({ available: true, ...state({ lap: 2, distance_m: 40 }) }, 5_000);
  clock = 7_000;
  race.reset();

  const view = race.view(7_000);
  assert.equal(view.elapsed, 0);
  assert.equal(view.playerPosition, 1);
  assert.equal(view.playerFinished, false);
  assert.equal(view.cars.length, 3);
  assert.ok(view.cars.every((car) => car.lap === 1 && car.totalDistanceM === 0));
});

test("raceLayoutLength follows closed and open layouts", () => {
  const closed: Layout = {
    layout_id: "test",
    closed: true,
    direction: "forward",
    points: [
      [0, 0, 0],
      [3, 0, 0],
      [3, 0, 4],
    ],
    half_width: 2,
  };
  const open: Layout = { ...closed, closed: false };
  assert.equal(raceLayoutLength(closed), 12);
  assert.equal(raceLayoutLength(open), 7);
});

import {
  compareRaceOrder,
} from "../src/race/race-director.ts";
import {
  computeRaceStandings,
  standingsToResultRows,
} from "../src/race/race-standings.ts";
import type { PlayerInfo, RaceProgressInfo } from "../src/net/protocol.ts";

const mpPlayers = (): PlayerInfo[] => [
  { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
  { id: 2, slot: 1, name: "Bob", ready: false, spectating: false },
  { id: 3, slot: 2, name: "Cara", ready: false, spectating: false },
];

const report = (
  playerId: number,
  overrides: Partial<RaceProgressInfo> = {},
): RaceProgressInfo => ({
  player_id: playerId,
  lap: 1,
  sector: 1,
  progress: 0,
  distance_m: 0,
  started: true,
  finished: false,
  finish_time: null,
  best_lap_time: null,
  ...overrides,
});

test("compareRaceOrder ranks finishes then distance then grid", () => {
  assert.ok(
    compareRaceOrder(
      { finished: true, finishTime: 60, totalDistanceM: 300, startRank: 2 },
      { finished: true, finishTime: 61, totalDistanceM: 400, startRank: 0 },
    ) < 0,
  );
  assert.ok(
    compareRaceOrder(
      { finished: false, finishTime: null, totalDistanceM: 210, startRank: 2 },
      { finished: false, finishTime: null, totalDistanceM: 150, startRank: 0 },
    ) < 0,
  );
  assert.ok(
    compareRaceOrder(
      { finished: false, finishTime: null, totalDistanceM: 100, startRank: 1 },
      { finished: false, finishTime: null, totalDistanceM: 100, startRank: 0 },
    ) > 0,
  );
});

test("multiplayer standings agree for every client's self id", () => {
  const progress = [
    report(1, { lap: 2, progress: 0.5, distance_m: 50 }),
    report(2, { lap: 3, progress: 0.1, distance_m: 10 }),
    report(3, {
      lap: 3,
      progress: 0.2,
      distance_m: 20,
      finished: true,
      finish_time: 90,
    }),
  ];
  const fromA = computeRaceStandings({
    totalLaps: 3,
    layoutLength: 100,
    selfId: 1,
    players: mpPlayers(),
    progress,
  });
  const fromB = computeRaceStandings({
    totalLaps: 3,
    layoutLength: 100,
    selfId: 2,
    players: mpPlayers(),
    progress,
  });
  assert.deepEqual(
    fromA.map((car) => [car.position, car.playerId, car.name]),
    [
      [1, 3, "Cara"],
      [2, 2, "Bob"],
      [3, 1, "Alice"],
    ],
  );
  assert.deepEqual(
    fromA.map((car) => car.playerId),
    fromB.map((car) => car.playerId),
  );
  assert.equal(fromA.find((car) => car.playerId === 1)?.isPlayer, true);
  assert.equal(fromB.find((car) => car.playerId === 2)?.isPlayer, true);
});

test("multiplayer standings exclude spectators and mark missing racers DNF", () => {
  const players = [
    ...mpPlayers(),
    { id: 4, slot: 3, name: "Watcher", ready: false, spectating: true },
  ];
  const standings = computeRaceStandings({
    totalLaps: 3,
    layoutLength: 100,
    selfId: 1,
    players,
    progress: [
      report(1, { finished: true, finish_time: 61 }),
      report(4, { lap: 3, progress: 0.9, distance_m: 90 }),
    ],
  });
  assert.deepEqual(
    standings.map((car) => car.playerId),
    [1, 2, 3],
  );
  assert.equal(standings.find((car) => car.playerId === 4), undefined);
  assert.equal(standings.find((car) => car.playerId === 2)?.dnf, true);
  assert.equal(standings.find((car) => car.playerId === 3)?.dnf, true);

  const rows = standingsToResultRows(standings, 3);
  assert.deepEqual(
    rows.map((row) => [row.position, row.name, row.timeText]),
    [
      [1, "Alice", "1:01.00"],
      [2, "Bob", "—"],
      [3, "Cara", "—"],
    ],
  );
  assert.equal(rows[0].isPlayer, true);
});

test("raceTotalDistanceM shares the behind-line and ahead-line grid rule", () => {
  assert.equal(
    raceTotalDistanceM({
      lap: 1,
      distanceM: 2,
      gridOffset: 95,
      started: false,
      layoutLength: 100,
    }),
    0,
  );
  assert.equal(
    raceTotalDistanceM({
      lap: 1,
      distanceM: 2,
      gridOffset: 95,
      started: true,
      layoutLength: 100,
    }),
    7,
  );
  assert.equal(
    raceTotalDistanceM({
      lap: 2,
      distanceM: 2,
      gridOffset: 95,
      started: true,
      layoutLength: 100,
    }),
    107,
  );
  assert.equal(
    raceTotalDistanceM({
      lap: 1,
      distanceM: 25,
      gridOffset: 20,
      started: true,
      layoutLength: 100,
    }),
    5,
  );
  assert.equal(
    raceTotalDistanceM({
      lap: 1,
      distanceM: 0,
      gridOffset: 20,
      started: false,
      layoutLength: 100,
    }),
    0,
  );
});

test("multiplayer standings apply behind-line grid offsets", () => {
  const gridOffsets = new Map([
    [1, 95],
    [2, 90],
    [3, 85],
  ]);
  const standings = (progress: RaceProgressInfo[]) =>
    computeRaceStandings({
      totalLaps: 3,
      layoutLength: 100,
      selfId: 1,
      players: mpPlayers(),
      progress,
      gridOffsets,
    });
  const ids = (progress: RaceProgressInfo[]) =>
    standings(progress).map((car) => car.playerId);

  const gridReports = [
    report(1, { started: false, distance_m: 95 }),
    report(2, { started: false, distance_m: 90 }),
    report(3, { started: false, distance_m: 85 }),
  ];
  const beforeCrossing = standings(gridReports);
  assert.deepEqual(
    beforeCrossing.map((car) => car.playerId),
    [1, 2, 3],
  );
  assert.ok(beforeCrossing.every((car) => car.totalDistanceM === 0));

  // One car crosses the line: it is ahead of the still grid-bound cars, not
  // last because its raw distance dropped to a small number.
  const oneCrossed = standings([
    gridReports[0],
    report(2, { distance_m: 3 }),
    gridReports[2],
  ]);
  assert.deepEqual(
    oneCrossed.map((car) => car.playerId),
    [2, 1, 3],
  );
  assert.ok(oneCrossed[0].totalDistanceM > 0);

  const twoCrossed = standings([
    gridReports[0],
    report(2, { distance_m: 3 }),
    report(3, { distance_m: 10 }),
  ]);
  assert.deepEqual(
    twoCrossed.map((car) => car.playerId),
    [3, 2, 1],
  );

  const allCrossed = standings([
    report(1, { distance_m: 50 }),
    report(2, { distance_m: 3 }),
    report(3, { distance_m: 10 }),
  ]);
  assert.deepEqual(
    allCrossed.map((car) => car.playerId),
    [1, 3, 2],
  );

  // Later progress changes positions again.
  assert.deepEqual(
    ids([
      report(1, { distance_m: 50 }),
      report(2, { lap: 2, distance_m: 5 }),
      report(3, { distance_m: 10 }),
    ]),
    [2, 1, 3],
  );
});

test("standings fall back to zero offset without a pre-start report", () => {
  const standings = computeRaceStandings({
    totalLaps: 3,
    layoutLength: 100,
    selfId: 1,
    players: mpPlayers(),
    progress: [
      report(1, { lap: 1, distance_m: 10 }),
      report(2, { lap: 1, distance_m: 20 }),
    ],
  });
  assert.deepEqual(
    standings.map((car) => [car.playerId, car.totalDistanceM]),
    [
      [2, 20],
      [1, 10],
      [3, 0],
    ],
  );
});
