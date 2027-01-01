import { expect, test } from "@playwright/test";

async function waitForDrive(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForGarage(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => (window as any).__garageViewerReady === true || (window as any).__garageViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

test("drive launcher lists the solo tracks", async ({ page }) => {
  await page.goto("/");
  const driveTrack = page.locator("#drive-track");
  await expect(driveTrack).toBeVisible();

  const values = await driveTrack
    .locator("option")
    .evaluateAll((options) =>
      options.map((option) => (option as HTMLOptionElement).value),
    );
  expect(values).toEqual([
    "skidpad05",
    "drift-sketchfab",
    "loop-spline-point-terrain",
  ]);

  await expect(driveTrack.locator('option[value="skidpad05"]')).toHaveText(
    "Skidpad 0.5",
  );
  await expect(driveTrack.locator('option[value="drift-sketchfab"]')).toHaveText(
    "Drift Tracks",
  );
  await expect(
    driveTrack.locator('option[value="loop-spline-point-terrain"]'),
  ).toContainText("Loop Spline");
  await expect(driveTrack.locator('option[value="race-loop"]')).toHaveCount(0);
});

test("race launcher offers the race-ready tracks and an AI drivers selector", async ({
  page,
}) => {
  await page.goto("/");
  await expect(page.locator("#race-form .panel-badge")).toHaveCount(0);

  const raceLaps = page.locator("#race-laps");
  await expect(raceLaps).toBeVisible();
  await expect(raceLaps).toHaveValue("3");
  await expect(raceLaps.locator("option")).toHaveCount(10);
  const lapValues = await raceLaps
    .locator("option")
    .evaluateAll((options) =>
      options.map((option) => (option as HTMLOptionElement).value),
    );
  expect(lapValues).toEqual([
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "10",
  ]);

  const raceAi = page.locator("#race-ai");
  await expect(raceAi).toBeVisible();
  await expect(raceAi).toHaveValue("3");
  await expect(raceAi.locator("option")).toHaveCount(9);
  await expect(raceAi.locator('option[value="9"]')).toHaveCount(1);

  const raceOpponents = page.locator("#race-opponents");
  await expect(raceOpponents).toBeVisible();
  await expect(raceOpponents).toHaveValue("category");
  await expect(raceOpponents.locator("option")).toHaveCount(2);
  await expect(raceOpponents.locator('option[value="category"]')).toHaveText(
    "Category",
  );
  await expect(raceOpponents.locator('option[value="same"]')).toHaveText(
    "Same car",
  );

  const raceTrack = page.locator("#race-track");
  await expect(raceTrack).toBeVisible();
  const values = await raceTrack
    .locator("option")
    .evaluateAll((options) =>
      options.map((option) => (option as HTMLOptionElement).value),
    );
  expect(values).toEqual(["drift-sketchfab", "loop-spline-point-terrain"]);
  await expect(
    raceTrack.locator('option[value="loop-spline-point-terrain"]'),
  ).toContainText("Loop Spline");
  await expect(raceTrack).toHaveValue("loop-spline-point-terrain");
});

test("race launcher persists the lap count and passes it to Drive", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/");
  const raceLaps = page.locator("#race-laps");
  await expect(raceLaps).toHaveValue("3");

  await raceLaps.selectOption("7");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.race.laps.v1")),
  ).toBe("7");

  await page.reload();
  await expect(page.locator("#race-laps")).toHaveValue("7");

  await page.locator("#race-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);
  expect(new URL(page.url()).searchParams.get("laps")).toBe("7");

  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeVisible();
  const drive = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
  }));
  expect(drive.error).toBeUndefined();
  await expect(page.locator("#race-lap")).toHaveText("1/7");
  expect(pageErrors).toEqual([]);
});

test("drive launcher starts a solo drive on the drift tracks", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/");
  await page.locator("#drive-track").selectOption("drift-sketchfab");
  await page.locator("#drive-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);

  const url = new URL(page.url());
  expect(url.searchParams.get("track")).toBe("drift-sketchfab");
  expect(url.searchParams.get("race")).toBe("0");
  expect(url.searchParams.has("opponents")).toBe(false);
  expect(await page.evaluate(() => localStorage.getItem("lapster.track.v1"))).toBe(
    "drift-sketchfab",
  );

  await waitForDrive(page);
  const drive = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
    telemetry: JSON.parse((window as any).__driveViewer.telemetry()),
  }));
  expect(drive.error).toBeUndefined();
  expect(drive.telemetry.track).toBe("drift-sketchfab");
  expect(drive.telemetry.aiCount).toBe(0);
  await expect(page.locator("#race-panel")).toBeHidden();
  await expect(page.locator("#race-countdown")).toBeHidden();
  await expect(page.locator("#race-overlay")).toBeHidden();
  await expect(page.locator("#race-results")).toBeHidden();
  expect(pageErrors).toEqual([]);
});

test("race launcher starts a three-AI race on the loop", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/");
  await page.locator("#race-track").selectOption("loop-spline-point-terrain");
  await page.locator("#race-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);

  const url = new URL(page.url());
  expect(url.searchParams.get("track")).toBe("loop-spline-point-terrain");
  expect(url.searchParams.get("race")).toBe("1");
  expect(url.searchParams.get("ai")).toBe("3");
  expect(url.searchParams.get("laps")).toBe("3");
  expect(url.searchParams.get("opponents")).toBe("category");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.race.track.v1")),
  ).toBe("loop-spline-point-terrain");

  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await expect(page.locator("#race-prerace")).toBeVisible();
  await page.locator("#race-ready").click();
  await expect(page.locator("#race-prerace")).toBeHidden();
  await page.waitForFunction(
    () => {
      const overlay = document.querySelector("#race-overlay");
      return overlay !== null && !overlay.hasAttribute("hidden");
    },
    undefined,
    { timeout: 10_000 },
  );

  const drive = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
    telemetry: JSON.parse((window as any).__driveViewer.telemetry()),
  }));
  expect(drive.error).toBeUndefined();
  expect(drive.telemetry.track).toBe("loop-spline-point-terrain");
  expect(drive.telemetry.raceAvailable).toBe(true);
  expect(drive.telemetry.aiCount).toBe(3);
  await expect(page.locator("#race-panel")).toBeVisible();
  await expect(page.locator("#race-overlay")).toBeVisible();
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    /^(1|2|3|4|5|GO)$/,
  );
  expect(pageErrors).toEqual([]);
});

test("race launcher uses the selected AI driver count", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/");
  await page.locator("#race-track").selectOption("loop-spline-point-terrain");
  await page.locator("#race-ai").selectOption("5");
  await page.locator("#race-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);

  const url = new URL(page.url());
  expect(url.searchParams.get("track")).toBe("loop-spline-point-terrain");
  expect(url.searchParams.get("race")).toBe("1");
  expect(url.searchParams.get("ai")).toBe("5");
  expect(url.searchParams.get("laps")).toBe("3");

  await waitForDrive(page);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).aiCount === 5,
    undefined,
    { timeout: 10_000 },
  );
  const drive = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
    telemetry: JSON.parse((window as any).__driveViewer.telemetry()),
  }));
  expect(drive.error).toBeUndefined();
  expect(drive.telemetry.aiCount).toBe(5);
  expect(pageErrors).toEqual([]);
});

test("race launcher persists the opponents mode and launches same-car AI", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/");
  const opponents = page.locator("#race-opponents");
  await expect(opponents).toHaveValue("category");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.race.opponents.v1")),
  ).toBe("category");

  await opponents.selectOption("same");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.race.opponents.v1")),
  ).toBe("same");

  await page.reload();
  await expect(page.locator("#race-opponents")).toHaveValue("same");

  await page.locator("#race-track").selectOption("loop-spline-point-terrain");
  await page.locator("#race-ai").selectOption("2");
  await page.locator("#race-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);

  const url = new URL(page.url());
  expect(url.searchParams.get("race")).toBe("1");
  expect(url.searchParams.get("ai")).toBe("2");
  expect(url.searchParams.get("opponents")).toBe("same");

  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  const drive = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
    info: JSON.parse((window as any).__driveViewer.info()),
    telemetry: JSON.parse((window as any).__driveViewer.telemetry()),
  }));
  expect(drive.error).toBeUndefined();
  expect(drive.info.slots).toHaveLength(3);
  expect(drive.info.slots[0]).toBe(drive.telemetry.car);
  expect(new Set(drive.info.slots).size).toBe(1);
  expect(drive.telemetry.aiCount).toBe(2);
  expect(pageErrors).toEqual([]);
});

test("launcher shows the stored car and opens the garage with it selected", async ({
  page,
}) => {
  await page.goto("/");
  await page.evaluate(() =>
    localStorage.setItem("lapster.car.v1", "sc-deckard-conejo"),
  );
  await page.reload();

  await expect(
    page.locator("#drive-form [data-selected-car-name]"),
  ).toHaveText("Deckard Conejo");
  await expect(
    page.locator("#race-form [data-selected-car-name]"),
  ).toHaveText("Deckard Conejo");
  await expect(page.locator("#drive-form .car-summary")).toHaveAttribute(
    "href",
    /\.\/web\/garage\//,
  );

  await page.locator("#drive-form .car-summary").click();
  await page.waitForURL(/\/web\/garage\//);
  await waitForGarage(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();

  const garage = await page.evaluate(() => ({
    error: (window as any).__garageViewerError,
    selected: JSON.parse((window as any).__garageViewer.bay_info()),
  }));
  expect(garage.error).toBeUndefined();
  expect(garage.selected.carId).toBe("sc-deckard-conejo");
});

test("/web/ no longer redirects to the root launcher", async ({ page }) => {
  await page.goto("/web/");
  expect(new URL(page.url()).pathname).toBe("/web/");
  await expect(page.locator("#drive-form")).toHaveCount(0);
  await expect(page.locator("#race-form")).toHaveCount(0);
});

test("drive launcher carries the drift car default paint", async ({ page }) => {
  await page.goto("/");
  await page.locator("#drive-category").selectOption("drift");
  await page.locator("#drive-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);

  const url = new URL(page.url());
  expect(url.searchParams.get("category")).toBe("drift");
  expect(url.searchParams.get("paint")).toBe("1");
});

test("garage lists cars in the selected category", async ({ page }) => {
  await page.goto("/web/garage/");
  await waitForGarage(page);
  await page.waitForFunction(
    () => JSON.parse((window as any).__garageViewer.bay_info()).loaded === true,
    undefined,
    { timeout: 30_000 },
  );

  const initial = await page.evaluate(() => {
    const viewer = (window as any).__garageViewer;
    return {
      error: (window as any).__garageViewerError,
      bays: JSON.parse(viewer.bay_list()),
      selected: JSON.parse(viewer.bay_info()),
      category: localStorage.getItem("lapster.category.v1"),
      menuButtons: document.querySelectorAll("#car-list button").length,
    };
  });
  expect(initial.error).toBeUndefined();
  expect(initial.category).toBe("road");
  expect(initial.bays.map((bay: any) => bay.carId)).toEqual([
    "mazda-rx7",
    "sc-deckard-conejo",
    "skort",
    "mercedes-190e-evo2",
    "shelby-gt500",
    "honda-s2000-gt",
    "renault-clio-cup",
    "lotus-3-eleven",
  ]);
  expect(initial.menuButtons).toBe(0);
  expect(initial.selected.carId).toBe("mazda-rx7");
  expect(initial.selected.loaded).toBe(true);

  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(
    () => JSON.parse((window as any).__garageViewer.bay_info()).loaded === true,
    undefined,
    { timeout: 30_000 },
  );
  const state = await page.evaluate(() => {
    const viewer = (window as any).__garageViewer;
    return {
      info: JSON.parse(viewer.bay_info()),
      asset: document.querySelector("#asset")?.textContent,
      drive: document.querySelector("#drive-car")?.getAttribute("href"),
      stored: localStorage.getItem("lapster.car.v1"),
    };
  });
  expect(state.info.carId).toBe("sc-deckard-conejo");
  expect(state.info.car.id).toBe("sc-deckard-conejo");
  expect(state.asset).toContain("sc-deckard-conejo");
  expect(state.drive).toContain("sc-deckard-conejo");
  expect(state.stored).toBe("sc-deckard-conejo");

  await page.goto("/web/garage/?category=gp67");
  await waitForGarage(page);
  await page.waitForFunction(
    () => JSON.parse((window as any).__garageViewer.bay_info()).loaded === true,
    undefined,
    { timeout: 30_000 },
  );
  const gp67 = await page.evaluate(() => {
    const viewer = (window as any).__garageViewer;
    return {
      bays: JSON.parse(viewer.bay_list()),
      selected: JSON.parse(viewer.bay_info()),
      category: localStorage.getItem("lapster.category.v1"),
    };
  });
  expect(gp67.category).toBe("gp67");
  expect(gp67.bays.map((bay: any) => bay.carId)).toEqual([
    "67gp-cavallo-123",
    "67gp-guthrie-eagle",
    "67gp-kuiper-t81",
    "67gp-mango-ms7",
    "67gp-murasama-37a",
    "67gp-upping-ut19",
  ]);
  expect(gp67.selected.carId).toBe("67gp-cavallo-123");
});

test("garage lists the drift car for the drift category", async ({ page }) => {
  await page.goto("/web/garage/?category=drift");
  await waitForGarage(page);
  await page.waitForFunction(
    () => JSON.parse((window as any).__garageViewer.bay_info()).loaded === true,
    undefined,
    { timeout: 30_000 },
  );
  const drift = await page.evaluate(() => {
    const viewer = (window as any).__garageViewer;
    return {
      error: (window as any).__garageViewerError,
      bays: JSON.parse(viewer.bay_list()),
      selected: JSON.parse(viewer.bay_info()),
      category: localStorage.getItem("lapster.category.v1"),
    };
  });
  expect(drift.error).toBeUndefined();
  expect(drift.category).toBe("drift");
  expect(drift.bays.map((bay: any) => bay.carId)).toEqual(["mazda-rx7-drift"]);
  expect(drift.selected.carId).toBe("mazda-rx7-drift");
});
