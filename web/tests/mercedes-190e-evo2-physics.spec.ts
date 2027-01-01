import { expect, test } from "@playwright/test";

const MERCEDES = "../../fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima";

test("Mercedes-Benz 190E Evo II uses mapped physics and drives", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto(`/web/drive/?car=${MERCEDES}`);
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );

  const initial = await page.evaluate(() => ({
    error: (window as any).__driveViewerError,
    debug: JSON.parse((window as any).__driveViewer.debug_info()),
    telemetry: JSON.parse((window as any).__driveViewer.telemetry()),
  }));
  expect(initial.error).toBeUndefined();
  expect(initial.telemetry.car).toBe("mercedes-190e-evo2");
  expect(initial.debug.car.mass).toBe(1340);
  expect(initial.debug.car.wheelbase).toBeCloseTo(2.674, 2);

  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.keyboard.down("w");
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear > 1,
    undefined,
    { timeout: 15_000 },
  );
  await page.keyboard.up("w");

  const moving = await page.evaluate(() =>
    JSON.parse((window as any).__driveViewer.telemetry()),
  );
  expect(moving.gear).toBeGreaterThan(1);
  expect(moving.speedKph).toBeGreaterThan(20);
  expect(moving.rpm).toBeGreaterThan(1_000);

  expect(pageErrors).toEqual([]);
});

test("Mercedes-Benz 190E Evo II garage paint picker recolors and persists", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await page.addInitScript(() => {
    localStorage.setItem("lapster.car.v1", "mercedes-190e-evo2");
  });

  await page.goto("/web/garage/?category=road&bay=4");
  await page.waitForFunction(
    () => (window as any).__garageViewerReady === true || (window as any).__garageViewerError,
    undefined,
    { timeout: 30_000 },
  );
  await page.waitForFunction(
    () => JSON.parse((window as any).__garageViewer.bay_info()).loaded === true,
    undefined,
    { timeout: 30_000 },
  );

  const initial = await page.evaluate(() => ({
    error: (window as any).__garageViewerError,
    bay: JSON.parse((window as any).__garageViewer.bay_info()),
  }));
  expect(initial.error).toBeUndefined();
  expect(initial.bay.carId).toBe("mercedes-190e-evo2");
  expect(initial.bay.recolorable).toBe(true);

  const panel = page.locator("#paint-panel");
  await expect(panel).toHaveClass(/paint-panel-visible/);
  await expect(page.locator("#paint-options .paint-swatch")).toHaveCount(8);

  await page
    .locator('#paint-options .paint-swatch[aria-label="Astral Silver Metallic"]')
    .click();

  const silver = await page.evaluate(() => ({
    bay: JSON.parse((window as any).__garageViewer.bay_info()),
    paint: localStorage.getItem("lapster.garage.paint.v1"),
  }));
  expect(silver.bay.paint).toBe(1);
  expect(silver.bay.paintName).toBe("Astral Silver Metallic");
  expect(silver.paint).toBe('{"mercedes-190e-evo2":1}');

  expect(pageErrors).toEqual([]);
});
