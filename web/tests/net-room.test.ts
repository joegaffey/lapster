import test from "node:test";
import assert from "node:assert/strict";

import {
  driveRoomUrl,
  lobbyInviteUrl,
  makeRoomCode,
  normalizeRaceLaps,
  normalizeRelayUrl,
  normalizeRoomCode,
  normalizeRoomMode,
} from "../src/net/room.ts";
import {
  parseServerMessage,
  validState,
  type RaceProgressInfo,
} from "../src/net/protocol.ts";
import {
  findTrack,
  loadSelectedTrack,
  USER_TRACK_OPTIONS,
} from "../src/ui/track-selection.ts";
import {
  joinMessage,
  raceProgressMessage,
  raceQuitVoteMessage,
  readyMessage,
} from "../src/net/relay.ts";

test("room codes are shareable and normalised", () => {
  for (let index = 0; index < 20; index += 1) {
    const code = makeRoomCode();
    assert.match(code, /^[A-HJ-NP-Z2-9]{6}$/);
    assert.equal(normalizeRoomCode(` ${code.toLowerCase()} `), code);
  }
  assert.equal(normalizeRoomCode("bad code"), null);
  assert.equal(normalizeRoomCode(""), null);
});

test("relay URLs normalise to websocket protocols", () => {
  assert.equal(
    normalizeRelayUrl("https://relay.example.test/ws", "https://page.example/"),
    "wss://relay.example.test/ws",
  );
  assert.equal(
    normalizeRelayUrl("ws://127.0.0.1:3000/ws", "http://127.0.0.1/"),
    "ws://127.0.0.1:3000/ws",
  );
  assert.equal(normalizeRelayUrl("", "https://page.example/"), null);
  assert.equal(normalizeRelayUrl("ftp://relay", "https://page.example/"), null);
});

test("invite links keep the room, car, and track", () => {
  const url = new URL(
    lobbyInviteUrl(
      "https://example.test/web/multiplayer/?password=secret#x",
      "ABC123",
      "mazda-rx7",
      "skidpad05",
      "wss://relay.example.test/ws",
    ),
  );
  assert.equal(url.searchParams.get("room"), "ABC123");
  assert.equal(url.searchParams.get("car"), "mazda-rx7");
  assert.equal(url.searchParams.get("track"), "skidpad05");
  assert.equal(url.searchParams.get("password"), null);
  assert.equal(url.searchParams.get("ws"), "wss://relay.example.test/ws");
  assert.equal(url.hash, "");
});

test("room URLs carry the selected category", () => {
  const invite = new URL(
    lobbyInviteUrl(
      "https://example.test/web/multiplayer/",
      "ABC123",
      "67gp-cavallo-123",
      "skidpad05",
      "wss://relay.example.test/ws",
      "gp67",
    ),
  );
  assert.equal(invite.searchParams.get("category"), "gp67");
  assert.equal(invite.searchParams.get("car"), "67gp-cavallo-123");

  const drive = new URL(
    driveRoomUrl(
      "https://example.test/web/drive/",
      "ABC123",
      "67gp-cavallo-123",
      "skidpad05",
      null,
      "gp67",
    ),
  );
  assert.equal(drive.searchParams.get("category"), "gp67");
  assert.equal(drive.searchParams.get("mp"), "1");
  assert.equal(drive.searchParams.get("car"), "67gp-cavallo-123");
});

test("protocol rejects malformed messages and state arrays", () => {
  assert.equal(parseServerMessage("not json"), null);
  assert.equal(parseServerMessage('{"type":"unknown"}'), null);
  assert.equal(
    parseServerMessage('{"type":"error","message":"room is full"}')?.type,
    "error",
  );
  assert.equal(validState(Array.from({ length: 64 }, () => 0)), true);
  assert.equal(validState([1, 2, 3]), false);
  assert.equal(validState(Array.from({ length: 64 }, () => Number.NaN)), false);
});

test("laps default, clamp, and reject non-numeric input", () => {
  assert.equal(normalizeRaceLaps(null), 5);
  assert.equal(normalizeRaceLaps(undefined), 5);
  assert.equal(normalizeRaceLaps(""), 5);
  assert.equal(normalizeRaceLaps("not-a-number"), 5);
  assert.equal(normalizeRaceLaps("0"), 1);
  assert.equal(normalizeRaceLaps("-3"), 1);
  assert.equal(normalizeRaceLaps("99"), 10);
  assert.equal(normalizeRaceLaps("7"), 7);
  assert.equal(normalizeRaceLaps(4.9), 4);
  assert.equal(normalizeRaceLaps("2", 8), 2);
});

test("invite and drive links round-trip the room laps", () => {
  const invite = new URL(
    lobbyInviteUrl(
      "https://example.test/web/multiplayer/",
      "ABC123",
      "mazda-rx7",
      "skidpad05",
      "wss://relay.example.test/ws",
      "road",
      7,
    ),
  );
  assert.equal(invite.searchParams.get("laps"), "7");
  assert.equal(normalizeRaceLaps(invite.searchParams.get("laps")), 7);
  assert.equal(invite.searchParams.get("category"), "road");

  const clamped = new URL(
    lobbyInviteUrl(
      "https://example.test/web/multiplayer/",
      "ABC123",
      "mazda-rx7",
      "skidpad05",
      null,
      null,
      42,
    ),
  );
  assert.equal(clamped.searchParams.get("laps"), "10");

  const drive = new URL(
    driveRoomUrl(
      "https://example.test/web/drive/",
      "ABC123",
      "mazda-rx7",
      "skidpad05",
      null,
      "road",
      3,
    ),
  );
  assert.equal(drive.searchParams.get("mp"), "1");
  assert.equal(drive.searchParams.get("laps"), "3");
  assert.equal(normalizeRaceLaps(drive.searchParams.get("laps")), 3);
});

test("join and ready messages carry the shared wire fields", () => {
  const join = joinMessage({
    room: "ABC123",
    password: "secret",
    name: "Driver",
    car: "mazda-rx7",
    track: "skidpad05",
  });
  assert.deepEqual(join, {
    type: "join",
    room: "ABC123",
    password: "secret",
    name: "Driver",
    car: "mazda-rx7",
    track: "skidpad05",
    mode: "free",
    laps: 5,
  });
  const withLaps = joinMessage({
    room: "ABC123",
    password: "",
    name: "Driver",
    car: "mazda-rx7",
    track: "skidpad05",
    mode: "race",
    laps: 8,
  });
  assert.equal(withLaps.laps, 8);
  assert.equal(withLaps.mode, "race");
  assert.deepEqual(readyMessage(true), { type: "ready", ready: true });
  assert.deepEqual(readyMessage(false), { type: "ready", ready: false });
});

test("race progress and quit-vote sends match the mirror shape", () => {
  const progress: RaceProgressInfo = {
    player_id: 2,
    lap: 3,
    sector: 2,
    progress: 0.4,
    distance_m: 1234.5,
    started: true,
    finished: false,
    finish_time: null,
    best_lap_time: 62.25,
  };
  assert.deepEqual(raceProgressMessage(9, progress), {
    type: "race_progress",
    race_id: 9,
    lap: 3,
    sector: 2,
    progress: 0.4,
    distance_m: 1234.5,
    started: true,
    finished: false,
    finish_time: null,
    best_lap_time: 62.25,
  });
  assert.deepEqual(raceQuitVoteMessage(9, true), {
    type: "race_quit_vote",
    race_id: 9,
    vote: true,
  });
});

test("protocol parses the new race messages", () => {
  const progress = {
    player_id: 1,
    lap: 2,
    sector: 3,
    progress: 0.5,
    distance_m: 500,
    started: true,
    finished: false,
    finish_time: null,
    best_lap_time: null,
  };
  assert.deepEqual(
    parseServerMessage(
      '{"type":"race_start","race_id":4,"laps":5,"countdown_ms":5000}',
    ),
    { type: "race_start", race_id: 4, laps: 5, countdown_ms: 5000 },
  );
  assert.deepEqual(
    parseServerMessage(
      JSON.stringify({ type: "race_progress", race_id: 4, progress }),
    ),
    { type: "race_progress", race_id: 4, progress },
  );
  assert.deepEqual(
    parseServerMessage(
      '{"type":"race_quit_vote","player_id":1,"votes":2,"total":3}',
    ),
    { type: "race_quit_vote", player_id: 1, votes: 2, total: 3 },
  );
  assert.deepEqual(
    parseServerMessage(
      JSON.stringify({
        type: "race_finished",
        race_id: 4,
        reason: "quit",
        progress: [progress],
      }),
    ),
    { type: "race_finished", race_id: 4, reason: "quit", progress: [progress] },
  );
  const welcome = parseServerMessage(
    '{"type":"welcome","player_id":1,"slot":0,"room":"ABC","car":"c","track":"t","mode":"race","laps":7,"max_players":4,"players":[],"states":[],"race":{"phase":"lobby","race_id":0,"countdown_ms":0,"progress":[]}}',
  );
  assert.equal(welcome?.type, "welcome");
  assert.equal(welcome?.type === "welcome" ? welcome.mode : null, "race");
});

import {
  canToggleReady,
  isRacingRemote,
  lobbyRows,
  nextReadyValue,
  racingPlayerCount,
} from "../src/net/race-lobby.ts";
import type { PlayerInfo } from "../src/net/protocol.ts";

const lobbyPlayers = (): PlayerInfo[] => [
  { id: 2, slot: 1, name: "Bob", ready: true, spectating: false },
  { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
  { id: 3, slot: 2, name: "Watcher", ready: false, spectating: true },
];

test("multiplayer lobby rows are stable and mark self/spectators", () => {
  const rows = lobbyRows(lobbyPlayers(), 1);
  assert.deepEqual(
    rows.map((row) => [row.playerId, row.name, row.ready, row.spectating, row.isSelf]),
    [
      [1, "Alice", false, false, true],
      [2, "Bob", true, false, false],
      [3, "Watcher", false, true, false],
    ],
  );
  assert.equal(racingPlayerCount(lobbyPlayers()), 2);
});

test("ready toggling is locked during the race and for active spectators", () => {
  const self = lobbyPlayers()[1];
  const spectator = { ...lobbyPlayers()[2], spectating: true };
  assert.equal(canToggleReady(self, "lobby", false), true);
  assert.equal(nextReadyValue(self, "lobby", false), true);
  assert.equal(canToggleReady(self, "lobby", true), false);
  assert.equal(canToggleReady(self, "countdown", false), false);
  assert.equal(canToggleReady(self, "running", false), false);
  assert.equal(canToggleReady(spectator, "lobby", false), false);
  assert.equal(canToggleReady(spectator, "running", false), false);
  assert.equal(canToggleReady(spectator, "finished", false), true);
  assert.equal(canToggleReady(undefined, "lobby", false), false);
});

test("quit vote and progress keeps the mirror wire shape", () => {
  assert.deepEqual(raceQuitVoteMessage(12, true), {
    type: "race_quit_vote",
    race_id: 12,
    vote: true,
  });
  const progress: RaceProgressInfo = {
    player_id: 2,
    lap: 2,
    sector: 3,
    progress: 0.25,
    distance_m: 250,
    started: true,
    finished: true,
    finish_time: 75.5,
    best_lap_time: 36.25,
  };
  assert.deepEqual(raceProgressMessage(12, progress), {
    type: "race_progress",
    race_id: 12,
    lap: 2,
    sector: 3,
    progress: 0.25,
    distance_m: 250,
    started: true,
    finished: true,
    finish_time: 75.5,
    best_lap_time: 36.25,
  });
});

test("spectating remotes are excluded from state, render, and proxy feeds", () => {
  assert.equal(isRacingRemote(undefined), false);
  assert.equal(isRacingRemote({ spectating: true }), false);
  assert.equal(isRacingRemote({ spectating: false }), true);
});

test("room mode defaults to free and round-trips through room URLs", () => {
  assert.equal(normalizeRoomMode(null), "free");
  assert.equal(normalizeRoomMode(undefined), "free");
  assert.equal(normalizeRoomMode(""), "free");
  assert.equal(normalizeRoomMode("free"), "free");
  assert.equal(normalizeRoomMode(" Race "), "race");
  assert.equal(normalizeRoomMode("RACE"), "race");
  assert.equal(normalizeRoomMode("spectate"), "free");

  const invite = new URL(
    lobbyInviteUrl(
      "https://example.test/web/multiplayer/",
      "ABC123",
      "mazda-rx7",
      "skidpad05",
      null,
      "road",
      5,
      "race",
    ),
  );
  assert.equal(invite.searchParams.get("mode"), "race");
  assert.equal(invite.searchParams.get("laps"), "5");

  const drive = new URL(
    driveRoomUrl(
      "https://example.test/web/drive/",
      "ABC123",
      "mazda-rx7",
      "skidpad05",
      null,
      "road",
      5,
      "free",
    ),
  );
  assert.equal(drive.searchParams.get("mp"), "1");
  assert.equal(drive.searchParams.get("mode"), "free");
  assert.equal(drive.searchParams.get("laps"), "5");
});

test("race-loop is hidden from user track lists but still resolves for tests", () => {
  const ids = USER_TRACK_OPTIONS.map((track) => track.id);
  assert.deepEqual(ids, [
    "skidpad05",
    "drift-sketchfab",
    "loop-spline-point-terrain",
  ]);
  assert.equal(ids.includes("race-loop"), false);
  assert.equal(findTrack("race-loop")?.id, "race-loop");
  assert.equal(findTrack("race-loop")?.testOnly, true);
  assert.equal(findTrack("loop-spline-point-terrain")?.testOnly, undefined);

  const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: { getItem: () => "race-loop" },
  });
  try {
    assert.equal(loadSelectedTrack().id, "skidpad05");
  } finally {
    if (original) {
      Object.defineProperty(globalThis, "localStorage", original);
    } else {
      delete (globalThis as any).localStorage;
    }
  }
});
