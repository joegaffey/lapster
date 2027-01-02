import { expect, test } from "@playwright/test";

async function waitForDrive(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

test("default demos use skidpad and the rx7 without url params", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/drive/");
  await waitForDrive(page);
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await page.waitForTimeout(500);
  const drive = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
    telemetry: JSON.parse((window as any).__driveViewer.telemetry()),
    race: JSON.parse((window as any).__driveViewer.race()),
    raceState: JSON.parse((window as any).__driveViewer.telemetry()).raceState,
  }));
  expect(drive.error).toBeUndefined();
  expect(drive.telemetry.car).toBe("mazda-rx7");
  expect(drive.telemetry.track).toBe("skidpad05");
  expect(drive.telemetry.contacts).toBe(4);
  expect(drive.telemetry.raceAvailable).toBe(false);
  expect(drive.telemetry.remoteSlots).toBe(0);
  expect(drive.telemetry.remoteCars).toEqual([]);
  expect(drive.telemetry.aiCount).toBe(0);
  expect(drive.race).toEqual({ available: false });
  expect(drive.raceState).toEqual({ available: false });
  await expect(page.locator("#race-panel")).toBeHidden();
  await expect(page.getByTestId("race-ai")).toBeHidden();
  await expect(page.locator("#race-countdown")).toBeHidden();
  await expect(page.locator("#race-overlay")).toBeHidden();
  await expect(page.locator("#race-results")).toBeHidden();

  await page.goto("/web/garage/");
  await page.waitForFunction(
    () => (window as any).__garageViewerReady === true || (window as any).__garageViewerError,
    undefined,
    { timeout: 30_000 },
  );
  await expect(page.locator("#viewer-loading")).toBeHidden();
  await page.waitForFunction(
    () => JSON.parse((window as any).__garageViewer.bay_info()).loaded === true,
    undefined,
    { timeout: 30_000 },
  );
  const garage = await page.evaluate(() => ({
    error: (window as any).__garageViewerError,
    asset: document.querySelector("#asset")?.textContent,
    bay: JSON.parse((window as any).__garageViewer.bay_info()),
    bays: JSON.parse((window as any).__garageViewer.bay_list()),
    debug: JSON.parse((window as any).__garageViewer.debug_info()),
  }));
  expect(garage.error).toBeUndefined();
  expect(garage.asset).toContain("concrete-garage + mazda-rx7");
  expect(garage.bay.carId).toBe("mazda-rx7");
  expect(garage.bay.loaded).toBe(true);
  expect(garage.bays.map((bay: any) => bay.carId)).toEqual([
    "mazda-rx7",
    "sc-deckard-conejo",
    "skort",
    "mercedes-190e-evo2",
    "shelby-gt500",
    "honda-s2000-gt",
    "renault-clio-cup",
    "lotus-3-eleven",
    "lancia-delta-evo2",
  ]);
  expect(await page.evaluate(() => localStorage.getItem("lapster.category.v1"))).toBe(
    "road",
  );
  expect(garage.debug.car.id).toBe("mazda-rx7");

  await page.goto("/web/track-viewer/");
  await page.waitForFunction(
    () => (window as any).__trackViewerReady === true || (window as any).__trackViewerError,
    undefined,
    { timeout: 30_000 },
  );
  await expect(page.locator("#viewer-loading")).toBeHidden();
  const track = await page.evaluate(() => ({
    error: (window as any).__trackViewerError,
    asset: document.querySelector("#asset")?.textContent,
    stats: document.querySelector("#stats")?.textContent,
  }));
  expect(track.error).toBeUndefined();
  expect(track.asset).toContain("skidpad05");
  expect(track.stats).toContain("draw calls32");
  expect(pageErrors).toEqual([]);
});
