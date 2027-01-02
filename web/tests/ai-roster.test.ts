import test from "node:test";
import assert from "node:assert/strict";

import {
  selectAiRoster,
  type AiRosterMode,
} from "../src/race/ai-roster.ts";
import type { CarCategory } from "../src/ui/car-selection.ts";

const ids = (
  category: CarCategory,
  player: string | null,
  count: number,
  mode?: AiRosterMode,
) => selectAiRoster(category, player, count, mode).map((car) => car.id);

test("gp67 roster uses every other car before repeating the player", () => {
  assert.deepEqual(ids("gp67", "67gp-cavallo-123", 6), [
    "67gp-guthrie-eagle",
    "67gp-kuiper-t81",
    "67gp-mango-ms7",
    "67gp-murasama-37a",
    "67gp-upping-ut19",
    "67gp-cavallo-123",
  ]);
  assert.deepEqual(ids("gp67", "67gp-cavallo-123", 8), [
    "67gp-guthrie-eagle",
    "67gp-kuiper-t81",
    "67gp-mango-ms7",
    "67gp-murasama-37a",
    "67gp-upping-ut19",
    "67gp-cavallo-123",
    "67gp-guthrie-eagle",
    "67gp-kuiper-t81",
  ]);
  assert.deepEqual(ids("gp67", "67gp-guthrie-eagle", 6), [
    "67gp-cavallo-123",
    "67gp-kuiper-t81",
    "67gp-mango-ms7",
    "67gp-murasama-37a",
    "67gp-upping-ut19",
    "67gp-guthrie-eagle",
  ]);
});

test("road roster cycles through the other cars before the player", () => {
  assert.deepEqual(ids("road", "mazda-rx7", 9), [
    "sc-deckard-conejo",
    "skort",
    "mercedes-190e-evo2",
    "shelby-gt500",
    "honda-s2000-gt",
    "renault-clio-cup",
    "lotus-3-eleven",
    "lancia-delta-evo2",
    "mazda-rx7",
  ]);
  assert.deepEqual(ids("road", "sc-deckard-conejo", 4), [
    "mazda-rx7",
    "skort",
    "mercedes-190e-evo2",
    "shelby-gt500",
  ]);
  assert.deepEqual(ids("road", "skort", 4), [
    "mazda-rx7",
    "sc-deckard-conejo",
    "mercedes-190e-evo2",
    "shelby-gt500",
  ]);
  assert.deepEqual(ids("road", "mercedes-190e-evo2", 4), [
    "mazda-rx7",
    "sc-deckard-conejo",
    "skort",
    "shelby-gt500",
  ]);
  assert.deepEqual(ids("road", "lotus-3-eleven", 9), [
    "mazda-rx7",
    "sc-deckard-conejo",
    "skort",
    "mercedes-190e-evo2",
    "shelby-gt500",
    "honda-s2000-gt",
    "renault-clio-cup",
    "lancia-delta-evo2",
    "lotus-3-eleven",
  ]);
});

test("player car is the last resort and count 0/1 is handled", () => {
  assert.deepEqual(ids("gp67", "67gp-cavallo-123", 0), []);
  assert.deepEqual(ids("gp67", "67gp-cavallo-123", 1), [
    "67gp-guthrie-eagle",
  ]);
  assert.deepEqual(ids("road", "mazda-rx7", 1), ["sc-deckard-conejo"]);
  assert.deepEqual(ids("road", "mazda-rx7", 0), []);
  assert.deepEqual(ids("gp67", "67gp-cavallo-123", -1), []);
});

test("unknown or empty category produces no AI cars", () => {
  assert.deepEqual(ids("truck" as CarCategory, "mazda-rx7", 3), []);
  assert.deepEqual(ids("truck" as CarCategory, "mazda-rx7", 3, "same"), []);
});

test("same-car roster fills every AI slot with the player's car", () => {
  const roster = selectAiRoster("road", "sc-deckard-conejo", 4, "same");
  assert.equal(roster.length, 4);
  assert.deepEqual(
    roster.map((car) => car.id),
    ["sc-deckard-conejo", "sc-deckard-conejo", "sc-deckard-conejo", "sc-deckard-conejo"],
  );
  assert.ok(roster.every((car) => car === roster[0]));
  assert.deepEqual(ids("gp67", "67gp-mango-ms7", 2, "same"), [
    "67gp-mango-ms7",
    "67gp-mango-ms7",
  ]);
  assert.deepEqual(ids("road", "mazda-rx7", 5, "category"), ids("road", "mazda-rx7", 5));
});

test("same-car mode falls back to the category roster for an unknown player", () => {
  assert.deepEqual(
    ids("gp67", "not-a-car", 6, "same"),
    selectAiRoster("gp67", "not-a-car", 6).map((car) => car.id),
  );
  assert.deepEqual(
    ids("gp67", "not-a-car", 6, "same"),
    [
      "67gp-cavallo-123",
      "67gp-guthrie-eagle",
      "67gp-kuiper-t81",
      "67gp-mango-ms7",
      "67gp-murasama-37a",
      "67gp-upping-ut19",
    ],
  );
  assert.deepEqual(
    ids("gp67", "mazda-rx7", 7, "same"),
    [
      "67gp-cavallo-123",
      "67gp-guthrie-eagle",
      "67gp-kuiper-t81",
      "67gp-mango-ms7",
      "67gp-murasama-37a",
      "67gp-upping-ut19",
      "67gp-cavallo-123",
    ],
  );
  assert.deepEqual(
    ids("road", null, 2, "same"),
    ["mazda-rx7", "sc-deckard-conejo"],
  );
});

test("same-car mode keeps count 0 and non-finite behavior", () => {
  assert.deepEqual(ids("road", "mazda-rx7", 0, "same"), []);
  assert.deepEqual(ids("road", "mazda-rx7", -2, "same"), []);
  assert.deepEqual(ids("road", "mazda-rx7", Number.NaN, "same"), []);
  assert.deepEqual(ids("road", "mazda-rx7", Number.POSITIVE_INFINITY, "same"), []);
});
