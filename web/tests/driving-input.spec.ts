import { expect, test, type Page } from "@playwright/test";
import { clickMenuControl } from "./menu-helpers";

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
      options: { index?: number; axes?: number[]; buttons?: number } = {},
    ) => ({
      id,
      index: options.index ?? 0,
      connected: true,
      mapping,
      axes: options.axes ?? [0, 0, 0, 0],
      buttons: Array.from({ length: options.buttons ?? 17 }, () => ({
        pressed: false,
        value: 0,
      })),
      timestamp: 0,
    });
    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: () => {
        const result: any[] = [];
        for (const pad of pads) {
          result[pad.index] = pad;
        }
        return result;
      },
    });
    (window as any).__connectFakeGamepad = (
      id: string,
      mapping = "standard",
      options: { index?: number; axes?: number[]; buttons?: number } = {},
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
      input: { button?: number; value?: number; axis?: number; axisValue?: number },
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
  await nextFrames(page);
}

async function tapPadButton(page: Page, id: string, button: number): Promise<void> {
  await setPadButton(page, id, button, 1);
  await setPadButton(page, id, button, 0);
}

async function connectPad(page: Page, id: string): Promise<void> {
  await page.evaluate((padId) => {
    (window as any).__connectFakeGamepad(padId, "standard", {});
  }, id);
  await nextFrames(page);
}

async function installFakeWheel(
  page: Page,
  options: { hasSteering?: boolean; steering?: number; channels?: Record<string, number> } = {},
): Promise<void> {
  await page.evaluate((opts) => {
    const wheel = (window as any).__wheelFfb;
    if (!wheel) {
      throw new Error("window.__wheelFfb unavailable");
    }
    let hasSteering = opts.hasSteering ?? true;
    let steering = opts.steering ?? 0;
    const channels: Record<string, number> = {
      throttle: 0,
      brake: 0,
      handbrake: 0,
      clutch: 0,
      ...(opts.channels ?? {}),
    };
    let stopCalls = 0;
    let telemetryCalls = 0;
    Object.defineProperty(wheel, "hasSteering", {
      configurable: true,
      get: () => hasSteering,
    });
    Object.defineProperty(wheel, "steering", {
      configurable: true,
      get: () => steering,
    });
    Object.defineProperty(wheel, "channels", {
      configurable: true,
      get: () => channels,
    });
    const originalStop = wheel.stop.bind(wheel);
    wheel.stop = (...args: unknown[]) => {
      stopCalls += 1;
      return originalStop(...args);
    };
    const originalUpdate = wheel.updateTelemetry.bind(wheel);
    wheel.updateTelemetry = (...args: unknown[]) => {
      telemetryCalls += 1;
      return originalUpdate(...args);
    };
    (window as any).__fakeWheel = {
      setSteering(value: number) {
        steering = value;
      },
      setChannel(name: string, value: number) {
        channels[name] = value;
      },
      setHasSteering(value: boolean) {
        hasSteering = value;
      },
      resetCounts() {
        stopCalls = 0;
        telemetryCalls = 0;
      },
      counts() {
        return {
          stop: stopCalls,
          telemetry: telemetryCalls,
          ffbActive: wheel.ffbActive === true,
        };
      },
    };
  }, options);
  await nextFrames(page);
}

async function setFakeWheel(
  page: Page,
  patch: { steering?: number; channels?: Record<string, number>; hasSteering?: boolean },
): Promise<void> {
  await page.evaluate((next) => {
    const wheel = (window as any).__fakeWheel;
    if (next.steering !== undefined) wheel.setSteering(next.steering);
    if (next.hasSteering !== undefined) wheel.setHasSteering(next.hasSteering);
    if (next.channels) {
      for (const [name, value] of Object.entries(next.channels)) {
        wheel.setChannel(name, value);
      }
    }
  }, patch);
  await nextFrames(page);
}

async function wheelCounts(
  page: Page,
): Promise<{ stop: number; telemetry: number; ffbActive: boolean }> {
  return page.evaluate(() => (window as any).__fakeWheel.counts());
}

async function telemetry(page: Page): Promise<any> {
  return page.evaluate(() =>
    JSON.parse((window as any).__driveViewer.telemetry()),
  );
}

async function openControls(page: Page): Promise<void> {
  await clickMenuControl(page, "#assists-open");
  await expect(page.locator("#assists-dialog")).toHaveAttribute("open", "");
  await page.locator("#tab-controls").click();
  await expect(page.locator("#settings-controls")).toBeVisible();
}

async function closeSettings(page: Page): Promise<void> {
  await page.locator("#assists-close").click();
  await expect(page.locator("#assists-dialog")).toBeHidden();
  await nextFrames(page, 3);
}

const DRIVE_URL =
  "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima";

test("auto owns driving with a steering wheel while gamepad non-driving actions still work", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(`${DRIVE_URL}&v=driving-input-auto`);
  await waitForDrive(page);
  await installFakeWheel(page, { hasSteering: true });
  const padId = "Fake Driving Gamepad";
  await connectPad(page, padId);
  await nextFrames(page, 3);

  await openControls(page);
  await expect(page.locator("#driving-input")).toHaveValue("auto");
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Wheel");
  await closeSettings(page);

  const start = await telemetry(page);
  await setFakeWheel(page, {
    steering: 1,
    channels: { throttle: 1 },
  });
  await page.waitForFunction(
    (startX) =>
      JSON.parse((window as any).__driveViewer.telemetry()).position[0] >
      startX + 0.05,
    start.position[0],
    { timeout: 10_000 },
  );
  const wheelDriving = await wheelCounts(page);
  expect(wheelDriving.telemetry).toBeGreaterThan(0);
  expect(wheelDriving.ffbActive).toBe(true);
  await setFakeWheel(page, {
    steering: 0,
    channels: { throttle: 0 },
  });

  // Gamepad Reset remains available while the wheel owns driving.
  await tapPadButton(page, padId, 2);
  await page.waitForFunction(
    () => {
      const state = JSON.parse((window as any).__driveViewer.telemetry());
      return (
        state.speedKph < 0.1 &&
        Math.abs(state.position[0]) < 0.01 &&
        Math.abs(state.position[2]) < 0.01
      );
    },
    undefined,
    { timeout: 10_000 },
  );
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
  );
  const reset = await telemetry(page);

  // Gamepad driving controls are ignored: no throttle, steer, or gear shift.
  await setPadButton(page, padId, 7, 1);
  await setPadAxis(page, padId, 0, -1);
  await tapPadButton(page, padId, 5);
  await nextFrames(page, 12);
  const ignored = await telemetry(page);
  expect(ignored.gear).toBe(0);
  expect(ignored.speedKph).toBeLessThan(0.5);
  expect(Math.abs(ignored.position[0] - reset.position[0])).toBeLessThan(0.02);
  await setPadButton(page, padId, 7, 0);
  await setPadAxis(page, padId, 0, 0);

  // Camera and Pause/Start remain available.
  await tapPadButton(page, padId, 3);
  await expect(page.locator("#camera-mode")).toHaveText("Camera: Bonnet");
  await tapPadButton(page, padId, 9);
  await expect(page.locator("#app-menu")).toBeVisible();
  await expect(page.locator("#menu-resume")).toBeVisible();
  await tapPadButton(page, padId, 9);
  await expect(page.locator("#app-menu")).toBeHidden();
  expect(pageErrors).toEqual([]);
});

test("selecting Gamepad moves driving to the gamepad and stops wheel FFB", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(`${DRIVE_URL}&v=driving-input-gamepad`);
  await waitForDrive(page);
  await installFakeWheel(page, { hasSteering: true });
  const padId = "Fake Owned Gamepad";
  await connectPad(page, padId);
  await nextFrames(page, 3);

  await openControls(page);
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Wheel");
  await page.locator("#driving-input").selectOption("gamepad");
  await expect(page.locator("#driving-input")).toHaveValue("gamepad");
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Gamepad");
  await closeSettings(page);

  await nextFrames(page, 6);
  expect((await wheelCounts(page)).ffbActive).toBe(false);
  await page.evaluate(() => (window as any).__fakeWheel.resetCounts());
  await nextFrames(page, 10);
  const idleCounts = await wheelCounts(page);
  expect(idleCounts.stop).toBe(0);
  expect(idleCounts.ffbActive).toBe(false);
  const telemetryBefore = idleCounts.telemetry;
  await nextFrames(page, 10);
  const stillIdle = await wheelCounts(page);
  expect(stillIdle.stop).toBe(0);
  expect(stillIdle.ffbActive).toBe(false);
  expect(stillIdle.telemetry).toBe(telemetryBefore);

  const start = await telemetry(page);
  await setPadButton(page, padId, 7, 1);
  await setPadAxis(page, padId, 0, -1);
  await page.waitForFunction(
    (startX) =>
      JSON.parse((window as any).__driveViewer.telemetry()).position[0] >
      startX + 0.05,
    start.position[0],
    { timeout: 10_000 },
  );
  await setPadButton(page, padId, 7, 0);
  await setPadAxis(page, padId, 0, 0);

  await tapPadButton(page, padId, 2);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
    undefined,
    { timeout: 10_000 },
  );
  const reset = await telemetry(page);

  // Wheel steering, throttle, and gear buttons are ignored while the gamepad
  // owns driving.
  await setFakeWheel(page, {
    steering: -1,
    channels: { throttle: 1, shiftUp: 1 },
  });
  await nextFrames(page, 10);
  await setFakeWheel(page, { channels: { shiftUp: 0 } });
  await nextFrames(page, 4);
  const ignored = await telemetry(page);
  expect(ignored.gear).toBe(0);
  expect(ignored.speedKph).toBeLessThan(0.5);
  expect(Math.abs(ignored.position[0] - reset.position[0])).toBeLessThan(0.02);
  expect((await wheelCounts(page)).telemetry).toBe(telemetryBefore);

  // Gamepad gear actions still work.
  await setFakeWheel(page, { steering: 0, channels: { throttle: 0 } });
  await tapPadButton(page, padId, 5);
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 1,
  );

  // Selecting Wheel reopens the FFB gate and resumes wheel telemetry.
  await openControls(page);
  await page.locator("#driving-input").selectOption("wheel");
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Wheel");
  await closeSettings(page);
  await nextFrames(page, 6);
  const resumed = await wheelCounts(page);
  expect(resumed.ffbActive).toBe(true);
  const telemetryResumed = resumed.telemetry;
  await nextFrames(page, 10);
  expect((await wheelCounts(page)).telemetry).toBeGreaterThan(telemetryResumed);
  expect(pageErrors).toEqual([]);
});

test("selecting Keyboard owns driving, ignores gamepad and wheel inputs, and clears queued gear keys", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page);
  await page.goto(`${DRIVE_URL}&v=driving-input-keyboard`);
  await waitForDrive(page);
  await installFakeWheel(page, { hasSteering: true });
  const padId = "Fake Inactive Gamepad";
  await connectPad(page, padId);
  await nextFrames(page, 3);

  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).gear === 0,
  );
  // A queued keyboard gear key while the wheel is active must not fire later.
  await page.keyboard.press("e");
  await nextFrames(page, 3);

  await openControls(page);
  await page.locator("#driving-input").selectOption("keyboard");
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Keyboard");
  await closeSettings(page);
  await nextFrames(page, 4);
  expect((await wheelCounts(page)).ffbActive).toBe(false);
  await page.evaluate(() => (window as any).__fakeWheel.resetCounts());
  await nextFrames(page, 10);
  expect((await wheelCounts(page)).telemetry).toBe(0);
  expect((await telemetry(page)).gear).toBe(0);

  const start = await telemetry(page);
  await setFakeWheel(page, {
    steering: -1,
    channels: { throttle: 1 },
  });
  await setPadButton(page, padId, 7, 1);
  await setPadAxis(page, padId, 0, 1);
  await nextFrames(page, 12);
  const inactive = await telemetry(page);
  expect(inactive.speedKph).toBeLessThan(0.5);
  expect(Math.abs(inactive.position[0] - start.position[0])).toBeLessThan(0.02);

  // Keyboard owns steering even while wheel and gamepad request the opposite.
  await page.keyboard.down("w");
  await page.keyboard.down("a");
  await page.waitForFunction(
    (startX) =>
      JSON.parse((window as any).__driveViewer.telemetry()).position[0] >
      startX + 0.05,
    start.position[0],
    { timeout: 10_000 },
  );
  await page.keyboard.up("a");
  await page.keyboard.up("w");
  expect(pageErrors).toEqual([]);
});

test("unavailable preferences fall back to keyboard, show fallback status, and persist", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await installFakeGamepads(page, true);
  await page.goto(`${DRIVE_URL}&v=driving-input-fallback`);
  await waitForDrive(page);

  await openControls(page);
  await expect(page.locator("#driving-input option")).toHaveText([
    "Auto (Wheel → Gamepad → Keyboard)",
    "Wheel",
    "Gamepad",
    "Keyboard",
  ]);
  await expect(page.locator("#driving-input")).toHaveValue("auto");
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Keyboard");
  await expect(
    page.locator("#driving-input-controls"),
  ).toContainText("Non-driving gamepad actions");

  await page.locator("#driving-input").selectOption("wheel");
  await expect(page.locator("#driving-input-status")).toHaveText(
    "Wheel unavailable — using keyboard",
  );
  await expect
    .poll(() =>
      page.evaluate(() =>
        JSON.parse(
          localStorage.getItem("lapster.driving-input.v1") ?? "null",
        )?.preference,
      ),
    )
    .toBe("wheel");

  await page.locator("#driving-input").selectOption("gamepad");
  await expect(page.locator("#driving-input-status")).toHaveText(
    "Gamepad unavailable — using keyboard",
  );

  await page.locator("#driving-input").selectOption("wheel");
  await closeSettings(page);

  await page.reload();
  await waitForDrive(page);
  await openControls(page);
  await expect(page.locator("#driving-input")).toHaveValue("wheel");
  await expect(page.locator("#driving-input-status")).toHaveText(
    "Wheel unavailable — using keyboard",
  );

  // Gamepad connection changes update the status while the dialog is open.
  await page.locator("#driving-input").selectOption("auto");
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Keyboard");
  const padId = "Fake Late Gamepad";
  await connectPad(page, padId);
  await expect(page.locator("#driving-input-status")).toHaveText("Active: Gamepad");
  await page.evaluate((id) => (window as any).__disconnectFakeGamepad(id), padId);
  await expect
    .poll(async () => page.locator("#driving-input-status").textContent())
    .toBe("Active: Keyboard");
  expect(pageErrors).toEqual([]);
});
