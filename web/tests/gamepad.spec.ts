import { expect, test, type Page } from "@playwright/test";

async function waitForDrive(page: Page) {
  await page.waitForFunction(
    () =>
      (window as any).__driveViewerReady === true ||
      (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();
}

async function installFakeGamepads(page: Page, disableHid = false) {
  await page.addInitScript(() => {
    const pads: any[] = [];
    const makePad = (
      id: string,
      mapping = "standard",
      options: {
        index?: number;
        axes?: number[];
        buttons?: number;
        connected?: boolean;
      } = {},
    ) => ({
      id,
      index: options.index ?? 0,
      connected: options.connected ?? true,
      mapping,
      axes: options.axes ?? [0, 0, 0, 0],
      buttons: Array.from({ length: options.buttons ?? 17 }, () => ({
        pressed: false,
        value: 0,
      })),
      timestamp: 0,
    });
    const getGamepads = () => {
      const result: any[] = [];
      for (const pad of pads) {
        result[pad.index] = pad;
      }
      return result;
    };
    (window as any).__fakeGamepads = pads;
    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: getGamepads,
    });
    (window as any).__connectFakeGamepad = (
      id: string,
      mapping = "standard",
      options: {
        index?: number;
        axes?: number[];
        buttons?: number;
        connected?: boolean;
      } = {},
    ) => {
      const existing = pads.find((pad: any) => pad.id === id);
      if (existing) {
        return existing;
      }
      let index = options.index;
      if (index === undefined) {
        index = 0;
        while (pads.some((pad: any) => pad.index === index)) {
          index += 1;
        }
      }
      const pad = makePad(id, mapping, { ...options, index });
      pads.push(pad);
      window.dispatchEvent(new Event("gamepadconnected"));
      return pad;
    };
    (window as any).__disconnectFakeGamepad = (id: string) => {
      const index = pads.findIndex((pad: any) => pad.id === id);
      if (index >= 0) {
        pads.splice(index, 1);
      }
      window.dispatchEvent(new Event("gamepaddisconnected"));
    };
    (window as any).__setFakePad = (
      id: string,
      input: {
        button?: number;
        value?: number;
        axis?: number;
        axisValue?: number;
      },
    ) => {
      const pad = pads.find((item: any) => item.id === id);
      if (!pad) {
        return;
      }
      if (input.button !== undefined) {
        const value = Math.max(0, Math.min(1, input.value ?? 0));
        pad.buttons[input.button] = { pressed: value > 0.5, value };
      }
      if (input.axis !== undefined) {
        pad.axes[input.axis] = input.axisValue ?? 0;
      }
    };
  });
  if (disableHid) {
    await page.addInitScript(() => {
      try {
        Object.defineProperty(navigator, "hid", {
          configurable: true,
          value: undefined,
        });
      } catch {
        // Ignore a non-configurable navigator.hid in this browser build.
      }
    });
  }
}

async function nextFrames(page: Page, count = 2): Promise<void> {
  await page.evaluate(
    (frames) =>
      new Promise<void>((resolve) => {
        let remaining = frames;
        const step = () => {
          remaining -= 1;
          if (remaining <= 0) {
            resolve();
          } else {
            requestAnimationFrame(step);
          }
        };
        requestAnimationFrame(step);
      }),
    count,
  );
}

async function setPadButton(
  page: Page,
  id: string,
  button: number,
  value: number,
): Promise<void> {
  await page.evaluate(
    ({ id, button, value }) => {
      (window as any).__setFakePad(id, { button, value });
    },
    { id, button, value },
  );
  await nextFrames(page);
}

async function setPadAxis(
  page: Page,
  id: string,
  axis: number,
  axisValue: number,
): Promise<void> {
  await page.evaluate(
    ({ id, axis, axisValue }) => {
      (window as any).__setFakePad(id, { axis, axisValue });
    },
    { id, axis, axisValue },
  );
}

async function tapPadButton(
  page: Page,
  id: string,
  button: number,
): Promise<void> {
  await setPadButton(page, id, button, 1);
  await setPadButton(page, id, button, 0);
}

async function connectPad(
  page: Page,
  id: string,
  options: {
    mapping?: string;
    index?: number;
    axes?: number[];
    buttons?: number;
    connected?: boolean;
  } = {},
): Promise<void> {
  await page.evaluate(
    ({ padId, connectOptions }) => {
      (window as any).__connectFakeGamepad(
        padId,
        connectOptions.mapping ?? "standard",
        connectOptions,
      );
    },
    { padId: id, connectOptions: options },
  );
  await nextFrames(page);
}

async function telemetry(page: Page): Promise<any> {
  return page.evaluate(() =>
    JSON.parse((window as any).__driveViewer.telemetry()),
  );
}

test("default bindings drive, steer, shift, and change camera", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=gamepad-drive",
  );
  await waitForDrive(page);
  const padId = "Fake Standard Gamepad";
  await connectPad(page, padId);

  await tapPadButton(page, padId, 5);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 1,
  );
  await tapPadButton(page, padId, 4);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
  );
  await tapPadButton(page, padId, 13);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === -1,
  );
  await tapPadButton(page, padId, 5);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 1,
  );

  await tapPadButton(page, padId, 3);
  await expect(page.locator("#camera-mode")).toHaveText("Camera: Bonnet");

  const start = await telemetry(page);
  await setPadButton(page, padId, 7, 1);
  await setPadAxis(page, padId, 0, -1);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).speedKph > 5,
    undefined,
    { timeout: 10_000 },
  );
  await page.waitForFunction(
    (startX) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.position[0] > startX + 0.05;
    },
    start.position[0],
    { timeout: 10_000 },
  );
  await setPadAxis(page, padId, 0, 0);
  await setPadButton(page, padId, 7, 0);
  expect(pageErrors).toEqual([]);
});

test("gamepad triggers select gears and reverse with auto gears", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=gamepad-auto-reverse",
  );
  await waitForDrive(page);
  const padId = "Fake Auto Reverse Gamepad";
  await connectPad(page, padId);

  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
    undefined,
    { timeout: 10_000 },
  );

  // The manual reverse action still selects reverse at rest.
  await tapPadButton(page, padId, 13);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === -1,
    undefined,
    { timeout: 10_000 },
  );
  await tapPadButton(page, padId, 2);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
    undefined,
    { timeout: 10_000 },
  );

  // RT from rest selects gear 1 and moves forward.
  const start = await telemetry(page);
  await setPadButton(page, padId, 7, 1);
  await page.waitForFunction(
    (startPosition) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return (
        state.gear === 1 &&
        state.speedKph > 5 &&
        Math.hypot(
          state.position[0] - startPosition[0],
          state.position[2] - startPosition[2],
        ) > 0.1
      );
    },
    start.position,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 0);
  const forward = await telemetry(page);
  expect(forward.gear).toBe(1);

  // LT while moving forward brakes.
  await setPadButton(page, padId, 6, 1);
  await page.waitForFunction(
    (before) =>
      JSON.parse((window as any).__driveViewer.telemetry()).speedKph <
      before - 0.25,
    forward.speedKph,
    { timeout: 10_000 },
  );

  // Holding LT through the stop gives neutral and stays stopped.
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.gear === 0 && state.speedKph < 0.05;
    },
    undefined,
    { timeout: 10_000 },
  );
  const held = await telemetry(page);
  expect(held.gear).toBe(0);
  expect(held.speedKph).toBeLessThan(0.05);
  await page.waitForFunction(
    (tick) => JSON.parse((window as any).__driveViewer.telemetry()).tick > tick + 5,
    held.tick,
    { timeout: 10_000 },
  );
  const stillHeld = await telemetry(page);
  expect(stillHeld.gear).toBe(0);
  expect(stillHeld.speedKph).toBeLessThan(0.05);

  // Release LT, wait a few frames, press LT again to select reverse and move.
  await setPadButton(page, padId, 6, 0);
  await nextFrames(page, 4);
  await page.waitForFunction(
    (tick) => JSON.parse((window as any).__driveViewer.telemetry()).tick > tick + 5,
    held.tick,
    { timeout: 10_000 },
  );
  const reverseStart = await telemetry(page);
  await setPadButton(page, padId, 6, 1);
  await page.waitForFunction(
    (startPosition) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return (
        state.gear === -1 &&
        state.speedKph > 2 &&
        Math.hypot(
          state.position[0] - startPosition[0],
          state.position[2] - startPosition[2],
        ) > 0.1
      );
    },
    reverseStart.position,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 6, 0);
  const reverse = await telemetry(page);
  expect(reverse.gear).toBe(-1);

  // RT while reversing brakes without selecting forward.
  await setPadButton(page, padId, 7, 1);
  await page.waitForFunction(
    (before) =>
      JSON.parse((window as any).__driveViewer.telemetry()).speedKph <
      before - 0.2,
    reverse.speedKph,
    { timeout: 10_000 },
  );
  const brakingReverse = await telemetry(page);
  expect(brakingReverse.gear).toBe(-1);
  expect(brakingReverse.speedKph).toBeLessThan(reverse.speedKph);

  // Holding RT through the stop returns to neutral; a second press goes forward.
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.gear === 0 && state.speedKph < 0.05;
    },
    undefined,
    { timeout: 10_000 },
  );
  const stoppedFromReverse = await telemetry(page);
  expect(stoppedFromReverse.gear).toBe(0);
  await setPadButton(page, padId, 7, 0);
  await nextFrames(page, 4);
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick + 5,
    stoppedFromReverse.tick,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 1);
  await page.waitForFunction(
    (startPosition) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return (
        state.gear === 1 &&
        state.speedKph > 5 &&
        Math.hypot(
          state.position[0] - startPosition[0],
          state.position[2] - startPosition[2],
        ) > 0.1
      );
    },
    stoppedFromReverse.position,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 0);
  const forwardAgain = await telemetry(page);
  expect(forwardAgain.gear).toBe(1);
  expect(pageErrors).toEqual([]);
});

test("manual reverse drives with RT on the Drift car", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/skidpad05/pack.sima&car=../../fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima&category=drift&v=gamepad-manual-reverse",
  );
  await waitForDrive(page);
  const padId = "Fake Manual Reverse Gamepad";
  await connectPad(page, padId);

  // Drift defaults turn auto gears off, so the engaged manual gear stays at rest.
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.gear === 1 && state.speedKph < 0.05;
    },
    undefined,
    { timeout: 10_000 },
  );

  // D-pad Down selects reverse at rest.
  await tapPadButton(page, padId, 13);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === -1,
    undefined,
    { timeout: 10_000 },
  );
  const reverseStart = await telemetry(page);

  // RT is throttle in any gear, so R + RT drives backward.
  await setPadButton(page, padId, 7, 1);
  await page.waitForFunction(
    (startPosition) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return (
        state.gear === -1 &&
        state.speedKph > 2 &&
        Math.hypot(
          state.position[0] - startPosition[0],
          state.position[2] - startPosition[2],
        ) > 0.1
      );
    },
    reverseStart.position,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 0);
  const reversing = await telemetry(page);
  expect(reversing.gear).toBe(-1);

  // LT remains brake in manual reverse and does not drive forward.
  await setPadButton(page, padId, 6, 1);
  await page.waitForFunction(
    (before) =>
      JSON.parse((window as any).__driveViewer.telemetry()).speedKph <
      before - 0.2,
    reversing.speedKph,
    { timeout: 10_000 },
  );
  const braking = await telemetry(page);
  expect(braking.gear).toBe(-1);
  expect(braking.speedKph).toBeLessThan(reversing.speedKph);
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.speedKph < 0.05;
    },
    undefined,
    { timeout: 10_000 },
  );
  const stopped = await telemetry(page);
  await page.waitForFunction(
    (tick) => JSON.parse((window as any).__driveViewer.telemetry()).tick > tick + 5,
    stopped.tick,
    { timeout: 10_000 },
  );
  const heldLt = await telemetry(page);
  expect(heldLt.gear).toBe(-1);
  expect(heldLt.speedKph).toBeLessThan(0.05);
  await setPadButton(page, padId, 6, 0);
  expect(pageErrors).toEqual([]);
});

test("manual sequential shifts cycle N and R on the Drift car", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/skidpad05/pack.sima&car=../../fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima&category=drift&v=gamepad-manual-sequential",
  );
  await waitForDrive(page);
  const padId = "Fake Manual Sequential Gamepad";
  await connectPad(page, padId);

  // Drift defaults turn auto gears off and start in first at rest.
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.gear === 1 && state.speedKph < 0.05;
    },
    undefined,
    { timeout: 10_000 },
  );

  // LB (button 4) shifts down: 1 -> N -> R at rest.
  await tapPadButton(page, padId, 4);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
    undefined,
    { timeout: 10_000 },
  );
  await tapPadButton(page, padId, 4);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === -1,
    undefined,
    { timeout: 10_000 },
  );

  // RB (button 5) shifts up: R -> N -> 1.
  await tapPadButton(page, padId, 5);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
    undefined,
    { timeout: 10_000 },
  );
  await tapPadButton(page, padId, 5);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 1,
    undefined,
    { timeout: 10_000 },
  );

  // Roll forward, shift to neutral, then shift down again while moving:
  // N -> R is refused until stopped.
  await setPadButton(page, padId, 7, 1);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).speedKph > 12,
    undefined,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 0);
  await tapPadButton(page, padId, 4);
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.gear === 0 && state.speedKph > 2;
    },
    undefined,
    { timeout: 10_000 },
  );
  const rollingNeutral = await telemetry(page);
  expect(rollingNeutral.gear).toBe(0);
  expect(rollingNeutral.speedKph).toBeGreaterThan(1.08);

  await tapPadButton(page, padId, 4);
  await page.waitForFunction(
    (tick) => JSON.parse((window as any).__driveViewer.telemetry()).tick > tick + 5,
    rollingNeutral.tick,
    { timeout: 10_000 },
  );
  const stillNeutral = await telemetry(page);
  expect(stillNeutral.gear).toBe(0);
  expect(stillNeutral.speedKph).toBeGreaterThan(1.08);
  expect(pageErrors).toEqual([]);
});

test("Start, Esc, and Resume pause and resume single-player simulation and audio", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=gamepad-pause",
  );
  await waitForDrive(page);
  const padId = "Fake Pause Gamepad";
  await connectPad(page, padId);

  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.waitForFunction(
    () =>
      (window as any).__driveAudio?.status === "running" &&
      (window as any).__driveAudio?.contextState === "running",
    undefined,
    { timeout: 15_000 },
  );

  // Start opens the menu, pauses the worker, and suspends audio.
  await tapPadButton(page, padId, 9);
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeVisible();
  await page.waitForFunction(
    () => (window as any).__driveAudio?.contextState === "suspended",
    undefined,
    { timeout: 10_000 },
  );
  await page.waitForTimeout(150);
  const frozen = await telemetry(page);
  await page.waitForTimeout(400);
  expect((await telemetry(page)).tick).toBe(frozen.tick);

  // Start closes the menu and resumes simulation and audio.
  await tapPadButton(page, padId, 9);
  await expect(page.locator("#app-menu")).toBeHidden();
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick,
    frozen.tick,
    { timeout: 10_000 },
  );
  await page.waitForFunction(
    () => (window as any).__driveAudio?.contextState === "running",
    undefined,
    { timeout: 10_000 },
  );

  // Escape toggles open then closed in single-player.
  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeVisible();
  const beforeEscClose = (await telemetry(page)).tick;
  await page.waitForTimeout(200);
  expect((await telemetry(page)).tick).toBe(beforeEscClose);
  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeHidden();
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick,
    beforeEscClose,
    { timeout: 10_000 },
  );

  // Resume item closes the menu and unpauses.
  await tapPadButton(page, padId, 9);
  await expect(page.locator("#menu-resume")).toBeVisible();
  const beforeResume = (await telemetry(page)).tick;
  await page.waitForTimeout(200);
  expect((await telemetry(page)).tick).toBe(beforeResume);
  await page.locator("#menu-resume").click();
  await expect(page.locator("#app-menu")).toBeHidden();
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick,
    beforeResume,
    { timeout: 10_000 },
  );
  expect(pageErrors).toEqual([]);
});

test("local race countdown and race clock freeze while paused and keep the pre-race hold", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto("/web/drive/?track=race-loop&ai=0&laps=1&v=gamepad-race-pause");
  await waitForDrive(page);
  await expect(page.locator("#race-prerace")).toBeVisible();
  const beforePrerace = (await telemetry(page)).tick;
  await page.waitForTimeout(300);
  expect((await telemetry(page)).tick).toBe(beforePrerace);

  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeVisible();
  await page.waitForTimeout(250);
  expect((await telemetry(page)).tick).toBe(beforePrerace);
  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeHidden();

  await page.locator("#race-ready").click();
  await expect(page.locator("#race-prerace")).toBeHidden();
  await page.waitForFunction(
    () =>
      document.querySelector("#race-overlay")?.getAttribute("data-state") ===
      "2",
    undefined,
    { timeout: 10_000 },
  );

  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeVisible();
  const frozenStep = await page
    .locator("#race-overlay")
    .getAttribute("data-state");
  await page.waitForTimeout(1_400);
  await expect(page.locator("#race-overlay")).toHaveAttribute(
    "data-state",
    frozenStep ?? "2",
  );
  expect((await telemetry(page)).tick).toBe(beforePrerace);

  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeHidden();
  await page.waitForTimeout(300);
  expect((await telemetry(page)).tick).toBe(beforePrerace);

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

  await page.keyboard.down("w");
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.raceState.available && state.raceState.started === true;
    },
    undefined,
    { timeout: 15_000 },
  );
  await page.keyboard.up("w");
  await page.waitForFunction(() => {
    const current = document.querySelector("#race-current")?.textContent ?? "";
    return current !== "0:00.00" && current !== "—";
  });

  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeVisible();
  const frozenRace = await page.evaluate(() => ({
    tick: JSON.parse((window as any).__driveViewer.telemetry()).tick,
    current: document.querySelector("#race-current")?.textContent ?? "",
    state: JSON.parse((window as any).__driveViewer.telemetry()).raceState
      .current_lap_time,
  }));
  await page.waitForTimeout(1_000);
  const whilePaused = await page.evaluate(() => ({
    tick: JSON.parse((window as any).__driveViewer.telemetry()).tick,
    current: document.querySelector("#race-current")?.textContent ?? "",
    state: JSON.parse((window as any).__driveViewer.telemetry()).raceState
      .current_lap_time,
  }));
  expect(whilePaused.tick).toBe(frozenRace.tick);
  expect(whilePaused.current).toBe(frozenRace.current);
  expect(whilePaused.state).toBe(frozenRace.state);

  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeHidden();
  await page.waitForFunction(
    (previous) => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return state.tick > previous.tick;
    },
    frozenRace,
    { timeout: 10_000 },
  );
  expect(pageErrors).toEqual([]);
});

test("Settings Controls configures gamepads without a wheel, persists per device, and resets", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page, true);
  const url =
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=gamepad-settings";
  await page.goto(url);
  await waitForDrive(page);
  const padA = "Fake Pad A";
  const padB = "Fake Pad B";
  await connectPad(page, padA);
  await page.locator("#menu-open").click();
  await page.locator("#assists-open").click();
  await expect(page.locator("#assists-dialog")).toHaveAttribute("open", "");
  await expect(page.locator("#tab-controls")).toBeVisible();
  await page.locator("#tab-controls").click();
  await expect(page.locator("#settings-controls")).toBeVisible();
  await expect(page.locator("#wheel-controls webhid-config-panel")).toHaveCount(0);
  await expect(page.locator("#gamepad-status")).toContainText(padA);
  await expect(
    page.locator('[data-testid^="gamepad-binding-"]'),
  ).toHaveCount(13);
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("Y");
  await expect(
    page.locator("#gamepad-binding-steer .gamepad-binding-value"),
  ).toHaveText("Left Stick X");

  // Clicking a row enters capture and the next button becomes the binding.
  await page.locator("#gamepad-binding-camera").click();
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("Press a button or move an axis…");
  await setPadButton(page, padA, 1, 1);
  await setPadButton(page, padA, 1, 0);
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("B");
  const stored = await page.evaluate(() =>
    JSON.parse(localStorage.getItem("lapster.gamepad.v1") ?? "null"),
  );
  expect(stored.version).toBe(1);
  expect(stored.devices[padA].camera).toEqual({ kind: "button", index: 1 });

  await page.locator("#assists-close").click();
  await expect(page.locator("#assists-dialog")).toBeHidden();

  // Remap persists across reload.
  await page.reload();
  await waitForDrive(page);
  await connectPad(page, padA);
  await page.locator("#menu-open").click();
  await page.locator("#assists-open").click();
  await page.locator("#tab-controls").click();
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("B");

  // A different gamepad keeps its own auto defaults and bindings.
  await page.evaluate((id) => (window as any).__disconnectFakeGamepad(id), padA);
  await connectPad(page, padB);
  await expect(page.locator("#gamepad-status")).toContainText(padB);
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("Y");
  await page.locator("#gamepad-binding-camera").click();
  await setPadButton(page, padB, 2, 1);
  await setPadButton(page, padB, 2, 0);
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("X");

  // Reset to auto clears overrides only for the active device.
  await page.locator("#gamepad-reset").click();
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("Y");
  const afterReset = await page.evaluate(() =>
    JSON.parse(localStorage.getItem("lapster.gamepad.v1") ?? "null"),
  );
  expect(afterReset.devices[padB]).toBeUndefined();
  expect(afterReset.devices[padA].camera).toEqual({
    kind: "button",
    index: 1,
  });

  await page.evaluate((id) => (window as any).__disconnectFakeGamepad(id), padB);
  await connectPad(page, padA);
  await expect(page.locator("#gamepad-status")).toContainText(padA);
  await expect(
    page.locator("#gamepad-binding-camera .gamepad-binding-value"),
  ).toHaveText("B");
  expect(pageErrors).toEqual([]);
});

test("multiple gamepads prefer the standard controller and support manual selection", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page, true);
  const url =
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=gamepad-multi-device";
  await page.goto(url);
  await waitForDrive(page);
  const speaker = "USB Speaker";
  const standard = "Fake Standard Gamepad";
  await connectPad(page, speaker, {
    index: 0,
    mapping: "",
    axes: [],
    buttons: 2,
  });
  await connectPad(page, standard, { index: 1, mapping: "standard" });

  // The real standard pad drives pause/Start even though the speaker is at
  // array index 0.
  await tapPadButton(page, standard, 9);
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeVisible();

  // Menu D-pad navigation also uses the standard pad rather than the speaker.
  await tapPadButton(page, standard, 13);
  await expect
    .poll(() => page.evaluate(() => document.activeElement?.id ?? ""))
    .toBe("menu-resume");

  await page.locator("#assists-open").click();
  await page.locator("#tab-controls").click();
  const deviceSelect = page.locator("#gamepad-device");
  await expect(deviceSelect).toHaveValue("");
  await expect(deviceSelect.locator("option")).toHaveCount(3);
  await expect(deviceSelect).toContainText(
    "Auto (prefer standard gamepad)",
  );
  await expect(deviceSelect).toContainText("USB Speaker · index 0 · mapping: —");
  await expect(deviceSelect).toContainText(
    "Fake Standard Gamepad · index 1 · mapping: standard",
  );
  await expect(page.locator("#gamepad-status")).toContainText(standard);
  await expect(page.locator("#gamepad-status")).not.toContainText("manual");
  await expect(page.locator("#gamepad-device-hint")).toContainText(
    "Multiple devices detected",
  );

  // Choosing the speaker overrides auto selection and persists.
  await deviceSelect.selectOption(speaker);
  await expect(page.locator("#gamepad-status")).toContainText(speaker);
  await expect(page.locator("#gamepad-status")).toContainText("manual device");
  expect(
    await page.evaluate(
      () => JSON.parse(localStorage.getItem("lapster.gamepad.v1") ?? "null").selectedDeviceId,
    ),
  ).toBe(speaker);

  // Auto returns to the standard gamepad and clears the stored preference.
  await deviceSelect.selectOption("");
  await expect(page.locator("#gamepad-status")).toContainText(standard);
  await expect(page.locator("#gamepad-status")).not.toContainText(
    "manual device",
  );
  expect(
    await page.evaluate(() => {
      const stored = JSON.parse(
        localStorage.getItem("lapster.gamepad.v1") ?? "null",
      );
      return stored?.selectedDeviceId;
    }),
  ).toBeUndefined();

  // Select the speaker again and confirm it survives reload.
  await deviceSelect.selectOption(speaker);
  await expect(page.locator("#gamepad-status")).toContainText(speaker);
  await page.reload();
  await waitForDrive(page);
  await connectPad(page, speaker, {
    index: 0,
    mapping: "",
    axes: [],
    buttons: 2,
  });
  await connectPad(page, standard, { index: 1, mapping: "standard" });
  await page.locator("#menu-open").click();
  await page.locator("#assists-open").click();
  await page.locator("#tab-controls").click();
  await expect(page.locator("#gamepad-device")).toHaveValue(speaker);
  await expect(page.locator("#gamepad-status")).toContainText(speaker);
  await page.locator("#gamepad-device").selectOption("");
  await expect(page.locator("#gamepad-status")).toContainText(standard);
  expect(pageErrors).toEqual([]);
});

test("D-pad, A, and B navigate the app menu", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=gamepad-menu-nav",
  );
  await waitForDrive(page);
  const padId = "Fake Nav Gamepad";
  await connectPad(page, padId);
  await page.locator("#menu-open").click();
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeVisible();

  const activeId = () =>
    page.evaluate(() => document.activeElement?.id ?? "");

  await tapPadButton(page, padId, 13);
  await expect.poll(activeId).toBe("menu-resume");
  await tapPadButton(page, padId, 13);
  await expect.poll(activeId).toBe("hud-toggle");
  await tapPadButton(page, padId, 12);
  await expect.poll(activeId).toBe("menu-resume");

  await page.waitForTimeout(150);
  const pausedTick = (await telemetry(page)).tick;
  await tapPadButton(page, padId, 0);
  await expect(page.locator("#app-menu")).toBeHidden();
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick,
    pausedTick,
    { timeout: 10_000 },
  );

  await page.locator("#menu-open").click();
  await expect(page.locator("#app-menu")).toBeVisible();
  await tapPadButton(page, padId, 1);
  await expect(page.locator("#app-menu")).toBeHidden();
  expect(pageErrors).toEqual([]);
});

test("multiplayer menu toggle never pauses simulation or audio", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  const players = [
    { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
  ];
  await page.routeWebSocket("**/ws", (ws) => {
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      if (msg.type === "join") {
        ws.send(
          JSON.stringify({
            type: "welcome",
            player_id: 1,
            slot: 0,
            room: msg.room,
            car: msg.car,
            track: msg.track,
            mode: "free",
            laps: msg.laps,
            max_players: 4,
            players,
            states: [],
            race: {
              phase: "lobby",
              race_id: 0,
              countdown_ms: 0,
              progress: [],
            },
          }),
        );
      }
    });
  });
  await page.goto(
    "/web/drive/?mp=1&room=FREE1&track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&laps=5&v=gamepad-mp-pause",
  );
  await waitForDrive(page);
  const padId = "Fake Multiplayer Gamepad";
  await connectPad(page, padId);

  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.waitForFunction(
    () =>
      (window as any).__driveAudio?.status === "running" &&
      (window as any).__driveAudio?.contextState === "running",
    undefined,
    { timeout: 15_000 },
  );

  await setPadButton(page, padId, 7, 1);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).speedKph > 5,
    undefined,
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 0);

  const beforeMenu = await telemetry(page);
  await tapPadButton(page, padId, 9);
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeHidden();
  await page.waitForTimeout(400);
  const afterMenu = await telemetry(page);
  expect(afterMenu.tick).toBeGreaterThan(beforeMenu.tick);
  expect(
    await page.evaluate(() => (window as any).__driveAudio?.contextState),
  ).toBe("running");

  await page.keyboard.press("Escape");
  await expect(page.locator("#app-menu")).toBeHidden();
  const afterClose = (await telemetry(page)).tick;
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick,
    afterClose,
    { timeout: 10_000 },
  );
  expect(pageErrors).toEqual([]);
});

test("multiplayer visibility change suspends audio without pausing the simulation", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  const players = [
    { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
  ];
  await page.routeWebSocket("**/ws", (ws) => {
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      if (msg.type === "join") {
        ws.send(
          JSON.stringify({
            type: "welcome",
            player_id: 1,
            slot: 0,
            room: msg.room,
            car: msg.car,
            track: msg.track,
            mode: "free",
            laps: msg.laps,
            max_players: 4,
            players,
            states: [],
            race: {
              phase: "lobby",
              race_id: 0,
              countdown_ms: 0,
              progress: [],
            },
          }),
        );
      }
    });
  });
  await page.goto(
    "/web/drive/?mp=1&room=VIS1&track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&laps=5&v=gamepad-mp-visibility",
  );
  await waitForDrive(page);

  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.waitForFunction(
    () =>
      (window as any).__driveAudio?.status === "running" &&
      (window as any).__driveAudio?.contextState === "running",
    undefined,
    { timeout: 15_000 },
  );

  await page.evaluate(() => {
    let hidden = false;
    Object.defineProperty(document, "hidden", {
      configurable: true,
      get: () => hidden,
    });
    (window as any).__setDocumentHidden = (value: boolean) => {
      hidden = value;
      document.dispatchEvent(new Event("visibilitychange"));
    };
  });

  await page.evaluate(() => (window as any).__setDocumentHidden(true));
  await page.waitForFunction(
    () => (window as any).__driveAudio?.contextState === "suspended",
    undefined,
    { timeout: 10_000 },
  );
  const hiddenTick = (await telemetry(page)).tick;
  await page.waitForFunction(
    (tick) =>
      JSON.parse((window as any).__driveViewer.telemetry()).tick > tick,
    hiddenTick,
    { timeout: 10_000 },
  );

  await page.evaluate(() => (window as any).__setDocumentHidden(false));
  await page.waitForFunction(
    () => (window as any).__driveAudio?.contextState === "running",
    undefined,
    { timeout: 10_000 },
  );
  expect(pageErrors).toEqual([]);
});
