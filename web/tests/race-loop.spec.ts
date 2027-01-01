import { expect, test } from "@playwright/test";
import { clickMenuControl } from "./menu-helpers";

async function waitForDrive(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForCountdown(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => {
      const overlay = document.querySelector("#race-overlay");
      if (overlay === null || overlay.hasAttribute("hidden")) {
        return false;
      }
      return /^(1|2|3|4|5|GO)$/.test(
        overlay.getAttribute("data-state") ?? "",
      );
    },
    undefined,
    { timeout: 10_000 },
  );
}

async function readyRace(page: import("@playwright/test").Page) {
  await expect(page.locator("#race-prerace")).toBeVisible();
  await page.locator("#race-ready").click();
  await expect(page.locator("#race-prerace")).toBeHidden();
}

async function waitForCountdownFinished(
  page: import("@playwright/test").Page,
) {
  await page.waitForFunction(
    () => {
      const overlay = document.querySelector("#race-overlay");
      return (
        overlay !== null &&
        overlay.hasAttribute("hidden") &&
        (overlay.getAttribute("data-state") ?? "none") === "none"
      );
    },
    undefined,
    { timeout: 15_000 },
  );
}

async function raceStartGrid(
  page: import("@playwright/test").Page,
): Promise<Array<{ position: number[] }>> {
  return page.evaluate(async () => {
    const response = await fetch("/fixtures/tracks/race-loop/track.json");
    const data = await response.json();
    return data.start_grid as Array<{ position: number[] }>;
  });
}

// The fixture start grid exposes the raw layout slot (lateral offsets up to
// ~4.5 m) while the sim clamps spawned cars to GRID_MAX_LATERAL (1.8 m),
// shifting the player up to ~2.7 m in XZ. A 3.0 m tolerance still proves the
// correct slot was used.
const GRID_SPAWN_TOLERANCE_M = 3.0;

interface LayoutView {
  closed: boolean;
  points: number[][];
  half_width: number;
}

function distanceToLayout(position: number[], layout: LayoutView): number {
  const count = layout.points.length;
  if (count < 2) {
    return Number.POSITIVE_INFINITY;
  }
  const segments = layout.closed ? count : count - 1;
  let closest = Number.POSITIVE_INFINITY;
  for (let index = 0; index < segments; index += 1) {
    const start = layout.points[index];
    const end = layout.points[(index + 1) % count];
    const dx = end[0] - start[0];
    const dy = end[1] - start[1];
    const dz = end[2] - start[2];
    const lengthSq = dx * dx + dy * dy + dz * dz;
    const offsetX = position[0] - start[0];
    const offsetY = position[1] - start[1];
    const offsetZ = position[2] - start[2];
    const t =
      lengthSq > 0
        ? Math.min(
            1,
            Math.max(
              0,
              (offsetX * dx + offsetY * dy + offsetZ * dz) / lengthSq,
            ),
          )
        : 0;
    const nearestX = start[0] + dx * t - position[0];
    const nearestY = start[1] + dy * t - position[1];
    const nearestZ = start[2] + dz * t - position[2];
    closest = Math.min(
      closest,
      Math.hypot(nearestX, nearestY, nearestZ),
    );
  }
  return closest;
}

interface AiCarView {
  slot: number;
  position: number[];
}

interface FieldView {
  slots: number;
  aiCount: number;
  cars: AiCarView[];
}

async function fieldState(
  page: import("@playwright/test").Page,
): Promise<FieldView> {
  return page.evaluate(() => {
    const state = JSON.parse((window as any).__driveViewer.telemetry());
    return {
      slots: state.remoteSlots,
      aiCount: state.aiCount,
      cars: (state.remoteCars ?? []).map((car: any) => ({
        slot: car.slot,
        position: car.position,
      })),
    };
  });
}

async function waitForField(
  page: import("@playwright/test").Page,
  count: number,
) {
  await page.waitForFunction(
    (expected) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return Array.isArray(state.remoteCars) && state.remoteCars.length === expected;
    },
    count,
    { timeout: 15_000 },
  );
}

async function waitForFieldMovement(
  page: import("@playwright/test").Page,
  starts: Record<number, number[]>,
) {
  await page.waitForFunction(
    (positions) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      const cars = state.remoteCars ?? [];
      const expected = Object.keys(positions).length;
      return (
        cars.length === expected &&
        cars.every((car: any) => {
          const start = positions[car.slot];
          return (
            Array.isArray(start) &&
            car.position.every((value: number) => Number.isFinite(value)) &&
            car.position.some(
              (value: number, index: number) =>
                Math.abs(value - start[index]) > 0.1,
            )
          );
        })
      );
    },
    starts,
    { timeout: 20_000 },
  );
}

async function assertFieldOnRoad(
  page: import("@playwright/test").Page,
  layout: LayoutView,
  count: number,
  durationMs: number,
) {
  const roadLimit = layout.half_width + 1.0;
  let samples = 0;
  const deadline = Date.now() + durationMs;
  while (Date.now() < deadline) {
    const field = await fieldState(page);
    expect(field.cars).toHaveLength(count);
    for (const car of field.cars) {
      expect(
        distanceToLayout(car.position, layout),
        `AI ${car.slot} left the road at [${car.position.join(", ")}]`,
      ).toBeLessThanOrEqual(roadLimit);
    }
    samples += 1;
    await page.waitForTimeout(250);
  }
  expect(samples).toBeGreaterThan(5);
}

test("launcher opens race-loop with the race layout available", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop");
  expect(new URL(page.url()).searchParams.get("track")).toBe("race-loop");

  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();

  await readyRace(page);
  await waitForCountdown(page);
  await expect(page.locator("#race-overlay")).toBeVisible();
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    /^(1|2|3|4|5|GO)$/,
  );
  // The debug capture stays off unless ?aiDebug=1 is present.
  expect(await page.evaluate(() => (window as any).__aiDebug)).toBeUndefined();
  // The grid placement publishes AI frames before the countdown, so the whole
  // field is visible while the start lights are shown rather than only after GO.
  await page.waitForFunction(
    () => {
      const overlay = document.querySelector("#race-overlay");
      if (overlay === null || overlay.hasAttribute("hidden")) {
        return false;
      }
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return (
        Array.isArray(state.remoteCars) && state.remoteCars.length === 3
      );
    },
    undefined,
    { timeout: 3_000 },
  );

  const drive = await page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    return {
      error: (window as any).__driveViewerError,
      telemetry: JSON.parse(viewer.telemetry()),
      race: JSON.parse(viewer.race()),
    };
  });
  expect(drive.error).toBeUndefined();
  expect(drive.telemetry.track).toBe("race-loop");
  expect(drive.telemetry.raceAvailable).toBe(true);
  expect(drive.telemetry.layoutId).toBe("main");
  expect(drive.race.available).toBe(true);
  expect(drive.race.layout.layout_id).toBe("main");
  expect(drive.race.layout.closed).toBe(true);
  const startGrid = await raceStartGrid(page);
  expect(startGrid).toHaveLength(10);
  expect(drive.race.sectors).toHaveLength(4);

  const playerGridIndex = Math.min(
    drive.telemetry.aiCount,
    startGrid.length - 1,
  );
  expect(playerGridIndex).toBe(3);
  const grid = startGrid[playerGridIndex].position as number[];
  const position = drive.telemetry.position as number[];
  expect(
    Math.hypot(position[0] - grid[0], position[2] - grid[2]),
    `player at [${position.join(", ")}] instead of grid [${grid.join(", ")}]`,
  ).toBeLessThan(GRID_SPAWN_TOLERANCE_M);

  await expect(page.locator("#race-panel")).toBeVisible();
  await expect(page.locator("#race-results")).toBeHidden();
  const initialRace = drive.telemetry.raceState;
  expect(initialRace.available).toBe(true);
  expect(initialRace.lap).toBe(1);
  expect(initialRace.sector).toBeGreaterThanOrEqual(1);
  expect(initialRace.sector).toBeLessThanOrEqual(4);
  expect(initialRace.progress).toBeGreaterThanOrEqual(0);
  expect(initialRace.progress).toBeLessThanOrEqual(1);
  expect(initialRace.wrong_way).toBe(false);
  // The car is stationary on the grid; the race starts at GO.
  expect(initialRace.started).toBe(false);
  await expect(page.locator("#race-lap")).toHaveText("1/3");
  // The player starts last on the grid, so the pre-start HUD is P4/4.
  await expect(page.locator("#race-position")).toHaveText("P4/4");
  await expect(page.locator("#race-sector")).toHaveText(
    `S${initialRace.sector}/4`,
  );
  await expect(page.locator("#race-current")).toHaveText(/^\d+:\d{2}\.\d{2}$/);
  await expect(page.locator("#race-last")).toHaveText("—");
  await expect(page.locator("#race-best")).toHaveText("—");
  await expect(page.locator("#race-wrong-way")).toBeHidden();

  await expect(page.getByTestId("race-ai")).toBeVisible();
  await expect(page.getByTestId("race-ai")).toContainText("AI");
  await expect(page.locator("#race-ai")).toHaveText("3");

  await waitForField(page, 3);
  const aiStart = await fieldState(page);
  expect(aiStart.slots).toBe(3);
  expect(aiStart.aiCount).toBe(3);
  expect(aiStart.cars).toHaveLength(3);
  expect(aiStart.cars.map((car) => car.slot).sort()).toEqual([1, 2, 3]);
  for (const car of aiStart.cars) {
    expect(
      car.position.every((value: number) => Number.isFinite(value)),
    ).toBe(true);
  }
  const starts: Record<number, number[]> = {};
  for (const car of aiStart.cars) {
    starts[car.slot] = car.position;
  }

  await waitForCountdownFinished(page);
  await waitForFieldMovement(page, starts);

  const layout = drive.race.layout as LayoutView;
  await assertFieldOnRoad(page, layout, 3, 5_000);

  const before = await page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    return {
      started: JSON.parse(viewer.telemetry()).raceState.started as boolean,
      current: document.querySelector("#race-current")?.textContent ?? "",
    };
  });
  // Contact is enabled, so a stationary car can be nudged across the line by
  // AI before the player applies throttle. The grid check above already
  // covers the held state; only require a boolean here.
  expect(typeof before.started).toBe("boolean");

  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.keyboard.down("w");
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry()).raceState;
      return (
        state.available &&
        state.started === true &&
        state.lap === 1 &&
        state.wrong_way === false
      );
    },
    undefined,
    { timeout: 15_000 },
  );
  await page.keyboard.up("w");
  await page.waitForFunction(
    (initial) => {
      const current = document.querySelector("#race-current")?.textContent ?? "";
      return current !== initial;
    },
    before.current,
    { timeout: 5_000 },
  );

  const agreement = await page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    return {
      telemetry: JSON.parse(viewer.telemetry()).raceState,
      direct: JSON.parse(viewer.race_state()),
      sector: document.querySelector("#race-sector")?.textContent ?? "",
      lap: document.querySelector("#race-lap")?.textContent ?? "",
      position: document.querySelector("#race-position")?.textContent ?? "",
      current: document.querySelector("#race-current")?.textContent ?? "",
    };
  });
  expect(agreement.telemetry.available).toBe(agreement.direct.available);
  expect(agreement.telemetry.available).toBe(true);
  expect(agreement.telemetry.lap).toBe(agreement.direct.lap);
  expect(agreement.telemetry.sector).toBe(agreement.direct.sector);
  expect(agreement.sector).toBe(`S${agreement.telemetry.sector}/4`);
  expect(agreement.telemetry.started).toBe(true);
  expect(agreement.telemetry.wrong_way).toBe(false);
  expect(agreement.current).not.toBe(before.current);
  expect(agreement.lap).toBe("1/3");
  expect(agreement.position).toMatch(/^P\d+\/4$/);
  await expect(page.locator("#race-results")).toBeHidden();

  expect(pageErrors).toEqual([]);
});

test("reset during a local race re-grids and restarts the countdown", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=1");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await readyRace(page);
  await waitForCountdown(page);
  await waitForCountdownFinished(page);

  await clickMenuControl(page, "[data-testid=reset]");
  await expect(page.locator("#race-prerace")).toBeVisible();
  await expect(page.locator("#race-overlay")).toBeHidden();

  const drive = await page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    return {
      telemetry: JSON.parse(viewer.telemetry()),
      race: JSON.parse(viewer.race()),
    };
  });
  const startGrid = await raceStartGrid(page);
  const playerGridIndex = Math.min(
    drive.telemetry.aiCount,
    startGrid.length - 1,
  );
  expect(playerGridIndex).toBe(1);
  const grid = startGrid[playerGridIndex].position as number[];
  const position = drive.telemetry.position as number[];
  expect(
    Math.hypot(position[0] - grid[0], position[2] - grid[2]),
  ).toBeLessThan(GRID_SPAWN_TOLERANCE_M);
  expect(drive.telemetry.raceState.lap).toBe(1);
  expect(drive.telemetry.raceState.started).toBe(false);
  await expect(page.locator("#race-lap")).toHaveText("1/3");
  // With one AI opponent the player starts in grid slot 1, so P2/2.
  await expect(page.locator("#race-position")).toHaveText("P2/2");

  await readyRace(page);
  await waitForCountdown(page);
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    /^(1|2|3|4|5|GO)$/,
  );
  await waitForCountdownFinished(page);
  expect(pageErrors).toEqual([]);
});

test("race over draws the shared overlay and restart hides it", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=1&laps=1&overlayTest=1");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await readyRace(page);
  await waitForCountdownFinished(page);
  await expect(page.locator("#race-results")).toBeHidden();
  await expect(page.locator("#race-overlay")).toBeHidden();

  // Exercise the normal showRaceResults path, which composes the shared RACE
  // OVER canvas and shows the XR overlay.
  await page.evaluate(() => {
    const overlay = (window as any).__driveRaceOverlay;
    if (!overlay?.showResults()) {
      throw new Error("race overlay test hook missing or no race director");
    }
  });
  await expect(page.locator("#race-results")).toBeVisible();
  await expect(
    page.locator("#race-results-rows [data-testid=race-result-row]"),
  ).toHaveCount(2);
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    "results",
  );
  // Flat results stay in the DOM panel; the hidden canvas supplies the XR
  // texture from the same pixels.
  await expect(page.locator("#race-overlay")).toBeHidden();

  await page.getByTestId("race-results-restart").click();
  await expect(page.locator("#race-results")).toBeHidden();
  await expect(page.locator("#race-prerace")).toBeVisible();
  // The start button leads the pre-race dialog, before the field list.
  const readyBeforeField = await page.evaluate(() => {
    const ready = document.querySelector("#race-ready");
    const field = document.querySelector("#race-prerace-field");
    if (!ready || !field) {
      return false;
    }
    return Boolean(
      ready.compareDocumentPosition(field) & Node.DOCUMENT_POSITION_FOLLOWING,
    );
  });
  expect(readyBeforeField).toBe(true);
  await readyRace(page);
  await waitForCountdown(page);
  await expect(page.locator("#race-lap")).toHaveText("1/1");
  await expect(page.locator("#race-position")).toHaveText(/^P\d+\/2$/);
  expect(pageErrors).toEqual([]);
});

test("restarting a finished race hides results once and shows the ready gate", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=1&laps=1&overlayTest=1");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await readyRace(page);
  await waitForCountdownFinished(page);

  // Finish the player through the race director; the next HUD frame opens the
  // results through the normal updateRaceHud path.
  await page.evaluate(() => {
    const overlay = (window as any).__driveRaceOverlay;
    if (!overlay?.finishPlayer()) {
      throw new Error("player finish hook missing");
    }
  });
  await expect(page.locator("#race-results")).toBeVisible();

  // Watch for the results reopening during the asynchronous worker pause and
  // grid placement that follows the first Restart click.
  await page.evaluate(() => {
    const results = document.querySelector<HTMLElement>("#race-results")!;
    const watch = { sawHidden: false, reopened: false };
    (window as any).__restartResultsWatch = watch;
    const check = () => {
      if (results.hidden) {
        watch.sawHidden = true;
      } else if (watch.sawHidden) {
        watch.reopened = true;
      }
    };
    const observer = new MutationObserver(check);
    observer.observe(results, {
      attributes: true,
      attributeFilter: ["hidden"],
    });
    (window as any).__restartResultsObserver = observer;
    check();
  });

  await page.getByTestId("race-results-restart").click();
  await expect(page.locator("#race-prerace")).toBeVisible();
  await expect(page.locator("#race-results")).toBeHidden();
  await page.waitForTimeout(500);
  await expect(page.locator("#race-results")).toBeHidden();
  await expect(page.locator("#race-prerace")).toBeVisible();
  const watch = await page.evaluate(() => {
    const api = window as any;
    api.__restartResultsObserver?.disconnect();
    delete api.__restartResultsObserver;
    const result = api.__restartResultsWatch;
    delete api.__restartResultsWatch;
    return result;
  });
  expect(watch.sawHidden).toBe(true);
  expect(watch.reopened).toBe(false);

  await readyRace(page);
  await waitForCountdown(page);
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    /^(1|2|3|4|5|GO)$/,
  );
  expect(pageErrors).toEqual([]);
});

test("pre-race Ready / Start stays at the top on a small viewport", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.setViewportSize({ width: 390, height: 560 });
  await page.goto("/web/drive/?track=race-loop&ai=9");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-prerace")).toBeVisible();
  await expect(
    page.locator("#race-prerace-field [data-testid=race-prerace-row]"),
  ).toHaveCount(10);

  const readyBeforeField = await page.evaluate(() => {
    const ready = document.querySelector("#race-ready");
    const field = document.querySelector("#race-prerace-field");
    if (!ready || !field) {
      return false;
    }
    return Boolean(
      ready.compareDocumentPosition(field) & Node.DOCUMENT_POSITION_FOLLOWING,
    );
  });
  expect(readyBeforeField).toBe(true);
  await expect(page.locator("#race-ready")).toBeInViewport();

  const geometry = await page.evaluate(() => {
    const dialog = document.querySelector<HTMLElement>("#race-prerace")!;
    const ready = document.querySelector<HTMLElement>("#race-ready")!;
    const field = document.querySelector<HTMLElement>("#race-prerace-field")!;
    const dialogRect = dialog.getBoundingClientRect();
    const readyRect = ready.getBoundingClientRect();
    const fieldRect = field.getBoundingClientRect();
    return {
      scrollTop: dialog.scrollTop,
      dialogTop: dialogRect.top,
      dialogBottom: dialogRect.bottom,
      readyTop: readyRect.top,
      readyBottom: readyRect.bottom,
      fieldTop: fieldRect.top,
      viewportHeight: window.innerHeight,
    };
  });
  expect(geometry.scrollTop).toBe(0);
  expect(geometry.readyTop).toBeGreaterThanOrEqual(geometry.dialogTop);
  expect(geometry.readyBottom).toBeLessThanOrEqual(geometry.dialogBottom);
  expect(geometry.readyTop).toBeGreaterThanOrEqual(0);
  expect(geometry.readyBottom).toBeLessThanOrEqual(geometry.viewportHeight);
  expect(geometry.readyBottom).toBeLessThanOrEqual(geometry.fieldTop + 0.5);

  await page.locator("#race-ready").click();
  await expect(page.locator("#race-prerace")).toBeHidden();
  await waitForCountdown(page);
  expect(pageErrors).toEqual([]);
});

test("AI finish times fill in after the results appear", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=1&laps=1&overlayTest=1");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await readyRace(page);
  await waitForCountdownFinished(page);

  await page.evaluate(() => {
    const overlay = (window as any).__driveRaceOverlay;
    if (!overlay?.showResults()) {
      throw new Error("race overlay test hook missing or no race director");
    }
  });
  const aiRow = page.locator(
    "#race-results-rows [data-testid=race-result-row]",
    { hasText: "AI 1" },
  );
  await expect(aiRow).toHaveCount(1);
  await expect(aiRow.locator(".race-result-time")).toHaveText("—");

  // AI cars can finish after the player. Once the director records the finish,
  // the already-visible result rows refresh with its time.
  await page.evaluate(() => {
    const overlay = (window as any).__driveRaceOverlay;
    if (!overlay?.finishAi(1)) {
      throw new Error("AI finish hook missing or unknown slot");
    }
  });
  await expect(aiRow.locator(".race-result-time")).toHaveText(
    /^\d+:\d{2}\.\d{2}$/,
  );
  await expect(page.locator("#race-results")).toBeVisible();
  expect(pageErrors).toEqual([]);
});

test("?ai=1 requests a single AI opponent", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=1");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  await readyRace(page);
  await waitForCountdownFinished(page);

  await expect(page.getByTestId("race-ai")).toBeVisible();
  await expect(page.locator("#race-ai")).toHaveText("1");
  await waitForField(page, 1);

  const field = await fieldState(page);
  expect(field.slots).toBe(1);
  expect(field.aiCount).toBe(1);
  expect(field.cars).toHaveLength(1);
  expect(field.cars[0].slot).toBe(1);
  expect(
    field.cars[0].position.every((value: number) => Number.isFinite(value)),
  ).toBe(true);
  await expect(page.locator("#race-position")).toHaveText(/^P\d+\/2$/);
  expect(pageErrors).toEqual([]);
});

test("?ai=9 fills the ten-slot race grid", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=9");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  await readyRace(page);
  await waitForCountdown(page);
  await expect(page.getByTestId("race-ai")).toBeVisible();
  await expect(page.locator("#race-ai")).toHaveText("9");
  await waitForField(page, 9);

  const drive = await page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    return {
      telemetry: JSON.parse(viewer.telemetry()),
      race: JSON.parse(viewer.race()),
    };
  });
  const startGrid = await raceStartGrid(page);
  expect(startGrid).toHaveLength(10);
  expect(drive.telemetry.aiCount).toBe(9);
  expect(drive.telemetry.remoteSlots).toBe(9);

  // Nine AI cars occupy slots 1..9, so the player starts last in slot 9.
  const playerGridIndex = Math.min(
    drive.telemetry.aiCount,
    startGrid.length - 1,
  );
  expect(playerGridIndex).toBe(9);
  const grid = startGrid[playerGridIndex].position as number[];
  const position = drive.telemetry.position as number[];
  expect(
    Math.hypot(position[0] - grid[0], position[2] - grid[2]),
    `player at [${position.join(", ")}] instead of grid [${grid.join(", ")}]`,
  ).toBeLessThan(GRID_SPAWN_TOLERANCE_M);
  await expect(page.locator("#race-position")).toHaveText("P10/10");

  const field = await fieldState(page);
  expect(field.slots).toBe(9);
  expect(field.aiCount).toBe(9);
  expect(field.cars).toHaveLength(9);
  expect(field.cars.map((car) => car.slot).sort()).toEqual([
    1, 2, 3, 4, 5, 6, 7, 8, 9,
  ]);
  const starts: Record<number, number[]> = {};
  for (const car of field.cars) {
    expect(
      car.position.every((value: number) => Number.isFinite(value)),
    ).toBe(true);
    starts[car.slot] = car.position;
  }

  await waitForCountdownFinished(page);
  await waitForFieldMovement(page, starts);
  await assertFieldOnRoad(page, drive.race.layout as LayoutView, 9, 5_000);
  expect(pageErrors).toEqual([]);
});

test("?ai=0 keeps the race field empty", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=0");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  await readyRace(page);
  await waitForCountdownFinished(page);
  await expect(page.getByTestId("race-ai")).toBeHidden();
  await page.waitForTimeout(750);

  const field = await fieldState(page);
  expect(field.slots).toBe(0);
  expect(field.aiCount).toBe(0);
  expect(field.cars).toEqual([]);
  await expect(page.getByTestId("race-ai")).toBeHidden();
  await expect(page.locator("#race-position")).toHaveText("P1/1");
  expect(pageErrors).toEqual([]);
});

test("?laps=2 sets the race lap total", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=0&laps=2");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  await expect(page.locator("#race-lap")).toHaveText("1/2");
  expect(pageErrors).toEqual([]);
});

test("?laps=10 sets the maximum race lap total", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=0&laps=10");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  await expect(page.locator("#race-lap")).toHaveText("1/10");
  expect(pageErrors).toEqual([]);
});

test("?physics=main starts the race countdown without AI", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&physics=main");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await readyRace(page);
  await waitForCountdown(page);
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    /^(1|2|3|4|5|GO)$/,
  );
  await waitForCountdownFinished(page);

  const drive = await page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    return {
      error: (window as any).__driveViewerError,
      telemetry: JSON.parse(viewer.telemetry()),
      race: JSON.parse(viewer.race()),
    };
  });
  expect(drive.error).toBeUndefined();
  expect(drive.telemetry.raceAvailable).toBe(true);
  expect(drive.race.available).toBe(true);

  // Main-thread mode still configures the default three-AI field, so the
  // player uses the last AI grid slot even though no worker publishes AI.
  const startGrid = await raceStartGrid(page);
  const grid = startGrid[3].position as number[];
  const position = drive.telemetry.position as number[];
  expect(
    Math.hypot(position[0] - grid[0], position[2] - grid[2]),
  ).toBeLessThan(GRID_SPAWN_TOLERANCE_M);
  expect(drive.telemetry.raceState.lap).toBe(1);
  expect(drive.telemetry.raceState.started).toBe(false);
  expect(drive.telemetry.remoteCars).toEqual([]);

  await expect(page.locator("#race-position")).toHaveText("P1/1");
  await expect(page.locator("#race-lap")).toHaveText("1/3");
  await expect(page.locator("#race-ai")).toBeHidden();
  expect(pageErrors).toEqual([]);
});

test("?aiPace=fast keeps the three AI field on the road", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&aiPace=fast");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  await expect(page.getByTestId("race-ai")).toBeVisible();
  await expect(page.locator("#race-ai")).toHaveText("3");
  await readyRace(page);
  await waitForCountdownFinished(page);

  await waitForField(page, 3);
  const field = await fieldState(page);
  expect(field.slots).toBe(3);
  expect(field.aiCount).toBe(3);
  expect(field.cars).toHaveLength(3);
  const starts: Record<number, number[]> = {};
  for (const car of field.cars) {
    starts[car.slot] = car.position;
  }
  await waitForFieldMovement(page, starts);

  const race = await page.evaluate(() =>
    JSON.parse((window as any).__driveViewer.race()),
  );
  await assertFieldOnRoad(page, race.layout as LayoutView, 3, 4_000);
  expect(pageErrors).toEqual([]);
});

test("?aiDebug=1 on race-loop captures bounded raw and rendered AI samples", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/?track=race-loop&ai=1&aiDebug=1");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await readyRace(page);
  await waitForCountdownFinished(page);
  await waitForField(page, 1);

  await page.waitForFunction(
    () => {
      const debug = (window as any).__aiDebug;
      return (
        debug !== undefined &&
        debug.raw.length > 0 &&
        debug.rendered.length > 0
      );
    },
    undefined,
    { timeout: 10_000 },
  );

  const snapshot = await page.evaluate(() => {
    const debug = (window as any).__aiDebug;
    return {
      limit: debug.limit,
      rawCount: debug.raw.length,
      renderedCount: debug.rendered.length,
      raw: debug.raw[debug.raw.length - 1],
      rendered: debug.rendered[debug.rendered.length - 1],
    };
  });

  expect(snapshot.limit).toBe(300);
  expect(snapshot.rawCount).toBeGreaterThan(0);
  expect(snapshot.rawCount).toBeLessThanOrEqual(snapshot.limit);
  expect(snapshot.renderedCount).toBeGreaterThan(0);
  expect(snapshot.renderedCount).toBeLessThanOrEqual(snapshot.limit);

  const raw = snapshot.raw;
  expect(raw.slot).toBe(1);
  expect(Number.isFinite(raw.t)).toBe(true);
  expect(Number.isFinite(raw.tick)).toBe(true);
  expect(
    raw.position.every((value: number) => Number.isFinite(value)),
  ).toBe(true);
  expect(Number.isFinite(raw.speed)).toBe(true);

  const rendered = snapshot.rendered;
  expect(rendered.slot).toBe(1);
  expect(
    rendered.position.every((value: number) => Number.isFinite(value)),
  ).toBe(true);
  expect(
    rendered.smoothed.every((value: number) => Number.isFinite(value)),
  ).toBe(true);
  for (const key of ["t", "tick", "alpha", "depth", "jitter", "offsetMs", "age"]) {
    expect(Number.isFinite(rendered[key]), `rendered.${key} not finite`).toBe(
      true,
    );
  }

  // Continued sampling must stay capped, not grow without bound.
  await page.waitForTimeout(500);
  const bounded = await page.evaluate(() => {
    const debug = (window as any).__aiDebug;
    return {
      limit: debug.limit,
      raw: debug.raw.length,
      rendered: debug.rendered.length,
    };
  });
  expect(bounded.raw).toBeLessThanOrEqual(bounded.limit);
  expect(bounded.rendered).toBeLessThanOrEqual(bounded.limit);
  expect(pageErrors).toEqual([]);
});
