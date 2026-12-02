import { expect, test } from "@playwright/test";
import { clickMenuControl } from "./menu-helpers";

test("skidpad grows stylized grass blades", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") pageErrors.push(message.text());
  });

  await page.goto(
    "/web/track-viewer/?track=../../fixtures/tracks/skidpad05/pack.sima&v=grass",
  );
  await page.waitForFunction(
    () => (window as any).__trackViewerReady === true || (window as any).__trackViewerError,
    undefined,
    { timeout: 30_000 },
  );
  await page.waitForTimeout(300);

  const info = await page.evaluate(() => ({
    error: (window as any).__trackViewerError,
    debug: JSON.parse((window as any).__trackViewer.debug_info()),
  }));
  expect(info.error).toBeUndefined();
  expect(info.debug.stats.grassBlades).toBeGreaterThan(50_000);
  expect(pageErrors).toEqual([]);
});

test("grass renders on the WebGL2 fallback", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") pageErrors.push(message.text());
  });
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, "gpu", {
      configurable: true,
      get: () => undefined,
    });
  });

  await page.goto(
    "/web/track-viewer/?track=../../fixtures/tracks/skidpad05/pack.sima&v=grass-webgl2",
  );
  await page.waitForFunction(
    () => (window as any).__trackViewerReady === true || (window as any).__trackViewerError,
    undefined,
    { timeout: 30_000 },
  );
  await page.waitForTimeout(300);

  const info = await page.evaluate(() => ({
    error: (window as any).__trackViewerError,
    debug: JSON.parse((window as any).__trackViewer.debug_info()),
    webgl2: Boolean(document.querySelector("#view")?.getContext("webgl2")),
  }));
  expect(info.error).toBeUndefined();
  expect(info.webgl2).toBe(true);
  expect(info.debug.stats.grassBlades).toBeGreaterThan(50_000);
  expect(pageErrors).toEqual([]);
});

test("grass window follows the car", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") pageErrors.push(message.text());
  });
  await page.addInitScript(() => {
    localStorage.setItem("lapster.settings.v3", JSON.stringify({ grassShader: true }));
  });

  await page.goto("/web/drive/?v=grass-follow");
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 45_000 },
  );

  const result = await page.evaluate(async () => {
    const viewer = (window as any).__driveViewer;
    await viewer.reset();
    const start = JSON.parse(viewer.telemetry()).position;
    for (let index = 0; index < 8; index += 1) {
      await viewer.simulate(0.5, 1.0, 0.0, 0.0, 1);
    }
    const end = JSON.parse(viewer.telemetry()).position;
    return Math.hypot(end[0] - start[0], end[2] - start[2]);
  }).catch((error: unknown) => {
    const message = error instanceof Error ? error.message : String(error);
    throw new Error(`${message}\n${pageErrors.join("\n")}`);
  });

  expect(result).toBeGreaterThan(20);
  expect(pageErrors).toEqual([]);
});

test("grass texture and shader toggles are independent", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") pageErrors.push(message.text());
  });

  await page.goto(
    "/web/track-viewer/?track=../../fixtures/tracks/skidpad05/pack.sima&v=grass-toggles",
  );
  await page.waitForFunction(
    () => (window as any).__trackViewerReady === true || (window as any).__trackViewerError,
    undefined,
    { timeout: 30_000 },
  );

  await clickMenuControl(page, "#assists-open");
  await page.click("#tab-graphics");
  await expect(page.locator("#grass-texture-toggle")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#grass-shader-toggle")).toHaveAttribute("aria-pressed", "false");

  await page.locator("#grass-texture-toggle").dispatchEvent("click");
  await page.locator("#grass-shader-toggle").dispatchEvent("click");
  await expect(page.locator("#grass-texture-toggle")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("#grass-shader-toggle")).toHaveAttribute("aria-pressed", "true");
  await page.waitForTimeout(300);
  expect(pageErrors).toEqual([]);
});

test("grass distance and amount sliders live-update the viewer", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") pageErrors.push(message.text());
  });

  await page.goto(
    "/web/track-viewer/?track=../../fixtures/tracks/skidpad05/pack.sima&v=grass-sliders",
  );
  await page.waitForFunction(
    () => (window as any).__trackViewerReady === true || (window as any).__trackViewerError,
    undefined,
    { timeout: 30_000 },
  );

  const viewerApi = await page.evaluate(() => {
    const viewer = (window as any).__trackViewer;
    return {
      distance: typeof viewer?.set_grass_distance,
      density: typeof viewer?.set_grass_density,
    };
  });
  expect(viewerApi).toEqual({
    distance: "function",
    density: "function",
  });

  await clickMenuControl(page, "#assists-open");
  await page.click("#tab-graphics");

  await expect(page.locator("#grass-distance")).toHaveValue("54");
  await expect(page.locator("#grass-distance-value")).toHaveText("54 m");
  await expect(page.locator("#grass-amount")).toHaveValue("100");
  await expect(page.locator("#grass-amount-value")).toHaveText("100%");

  const setRange = async (selector: string, value: string) => {
    await page.locator(selector).evaluate((element, next) => {
      const input = element as HTMLInputElement;
      input.value = next;
      input.dispatchEvent(new Event("input", { bubbles: true }));
    }, value);
  };

  await setRange("#grass-distance", "30");
  await expect(page.locator("#grass-distance-value")).toHaveText("30 m");

  await setRange("#grass-amount", "40");
  await expect(page.locator("#grass-amount-value")).toHaveText("40%");

  await page.locator("#assists-reset").dispatchEvent("click");
  await expect(page.locator("#grass-distance-value")).toHaveText("54 m");
  await expect(page.locator("#grass-amount-value")).toHaveText("100%");

  await page.waitForTimeout(300);
  expect(pageErrors).toEqual([]);
});
