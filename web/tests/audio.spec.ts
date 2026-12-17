import { expect, test } from "@playwright/test";
import { clickMenuControl } from "./menu-helpers";

async function waitForReady(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

test("audio worklet starts and mutes from the toolbar", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=audio",
  );
  await waitForReady(page);

  const button = page.locator("#audio-toggle");
  await expect(button).toBeEnabled();
  await expect(button).toHaveText("Audio: Tap to start");
  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await page.waitForTimeout(500);

  const state = await page.evaluate(() => {
    const audio = (window as any).__driveAudio;
    return {
      status: audio.status,
      contextState: audio.contextState,
      muted: audio.muted,
      level: audio.level(),
    };
  });
  expect(state.status).toBe("running");
  expect(state.contextState).toBe("running");
  expect(state.muted).toBe(false);
  expect(state.level).toBeGreaterThan(0);
  await expect(button).toHaveText("Audio: On");
  await expect(button).toHaveAttribute("aria-pressed", "true");

  await clickMenuControl(page, "#audio-toggle");
  await expect(button).toHaveText("Audio: Muted");
  await expect(button).toHaveAttribute("aria-pressed", "false");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.contextState === "running",
    undefined,
    { timeout: 10_000 },
  );
  expect(
    await page.evaluate(() => (window as any).__driveAudio?.muted),
  ).toBe(true);
  expect(pageErrors).toEqual([]);
});

test("audio starts on the first interaction by default on mobile", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=audio-mobile-default",
  );
  await waitForReady(page);

  const button = page.locator("#audio-toggle");
  await expect(button).toHaveText("Audio: Tap to start");
  await page.locator("#menu-open").click();
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await expect(button).toHaveText("Audio: On");
});

test("audio follows the vehicle rpm and speed", async ({ page }) => {
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=audio-sync",
  );
  await waitForReady(page);
  await clickMenuControl(page, "#audio-toggle");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );

  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.keyboard.down("w");
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).speedKph > 15,
    undefined,
    { timeout: 10_000 },
  );
  await page.waitForTimeout(500);

  const state = await page.evaluate(() => {
    const game = JSON.parse((window as any).__driveViewer.telemetry());
    const audio = (window as any).__driveAudio.state();
    return {
      gameRpm: game.rpm,
      gameSpeedKph: game.speedKph,
      gameGear: game.gear,
      audio,
      road: (window as any).__driveAudio.roadState(),
    };
  });
  await page.keyboard.up("w");

  expect(Math.abs(state.audio.rpm - state.gameRpm)).toBeLessThan(1_200);
  expect(Math.abs(state.audio.speedKph - state.gameSpeedKph)).toBeLessThan(1);
  expect(state.audio.gear).toBe(state.gameGear);
  expect(state.audio.clutch).toBe(1);
  expect(Math.abs(state.audio.clutchSlip)).toBeLessThan(50);
  expect(
    state.road.asphalt +
      state.road.concrete +
      state.road.kerb +
      state.road.grass +
      state.road.dirt,
  ).toBeGreaterThan(0);
  expect(state.road.gain).toBeGreaterThan(0);
});

test("audio rpm is conditioned during launch", async ({ page }) => {
  await page.goto(
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=audio-judder",
  );
  await waitForReady(page);
  await clickMenuControl(page, "#audio-toggle");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.keyboard.down("w");

  const samples = await page.evaluate(async () => {
    const out: Array<{ t: number; game: number; audio: number }> = [];
    const start = performance.now();
    await new Promise<void>((resolve) => {
      const step = (now: number) => {
        const game = JSON.parse((window as any).__driveViewer.telemetry());
        const audio = (window as any).__driveAudio.state();
        out.push({ t: now, game: game.rpm, audio: audio.rpm });
        if (now - start < 1_200) {
          requestAnimationFrame(step);
        } else {
          resolve();
        }
      };
      requestAnimationFrame(step);
    });
    return out;
  });
  await page.keyboard.up("w");

  let maxAudioRate = 0;
  for (let index = 1; index < samples.length; index += 1) {
    const dt = (samples[index].t - samples[index - 1].t) / 1000;
    if (dt <= 0.001) {
      continue;
    }
    maxAudioRate = Math.max(
      maxAudioRate,
      Math.abs(samples[index].audio - samples[index - 1].audio) / dt,
    );
  }
  expect(maxAudioRate).toBeLessThan(15_000);
});

test("tire screech responds to lateral slip", async ({ page }) => {
  await page.goto("/web/drive/?v=audio-tyre");
  await waitForReady(page);
  await clickMenuControl(page, "#audio-toggle");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.keyboard.down("w");
  await page.waitForFunction(
    () => JSON.parse((window as any).__driveViewer.telemetry()).speedKph > 25,
    undefined,
    { timeout: 15_000 },
  );
  await page.keyboard.down("a");
  await page.waitForFunction(
    () => (window as any).__driveAudio.tireState().gain > 0.03,
    undefined,
    { timeout: 10_000 },
  );
  await page.keyboard.up("a");
  await page.keyboard.up("w");
  const tire = await page.evaluate(() => (window as any).__driveAudio.tireState());
  expect(tire.slip).toBeGreaterThan(0.02);
  expect(tire.gain).toBeGreaterThan(0.03);
});

test("tire screech responds to straight-line wheelspin", async ({ page }) => {
  await page.goto("/web/drive/?v=audio-tyre-straight");
  await waitForReady(page);
  await clickMenuControl(page, "#audio-toggle");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await page.evaluate(() => {
    (window as any).__driveViewer.set_traction_control(false);
    (window as any).__driveViewer.set_abs_control(false);
    (window as any).__driveViewer.reset();
  });
  await page.locator("#view").click({ position: { x: 640, y: 360 } });
  await page.keyboard.down("w");
  await page.waitForFunction(
    () => (window as any).__driveAudio.tireState().gain > 0.02,
    undefined,
    { timeout: 10_000 },
  );
  await page.keyboard.up("w");
  const tire = await page.evaluate(() => (window as any).__driveAudio.tireState());
  expect(tire.slip).toBeGreaterThan(0.1);
  expect(tire.gain).toBeGreaterThan(0.02);
});

test("audio preference survives reload and starts on the first gesture", async ({ page }) => {
  const url =
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=audio-preference";
  await page.goto(url);
  await waitForReady(page);
  const button = page.locator("#audio-toggle");
  await page.locator("#menu-open").click();
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await expect(button).toHaveText("Audio: On");

  await page.reload();
  await waitForReady(page);
  await expect(button).toHaveText("Audio: Tap to start");
  expect(
    await page.evaluate(() => (window as any).__driveAudio?.status),
  ).toBe("off");

  await page.keyboard.press("w");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await expect(button).toHaveText("Audio: On");

  await clickMenuControl(page, "#audio-toggle");
  await expect(button).toHaveText("Audio: Muted");
  await page.reload();
  await waitForReady(page);
  await expect(button).toHaveText("Audio: Tap to start");
  await page.keyboard.press("w");
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  expect(
    await page.evaluate(() => (window as any).__driveAudio?.muted),
  ).toBe(true);
});

test("main-thread fallback starts player audio with AI requested", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto(
    "/web/drive/?track=race-loop&race=1&ai=2&category=gp67&physics=main&v=audio-main-ai",
  );
  await waitForReady(page);
  await page.locator("#race-ready").click();
  await expect(page.locator("#race-prerace")).toBeHidden();
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await page.waitForTimeout(1000);

  const state = await page.evaluate(() => {
    const audio = (window as any).__driveAudio;
    return {
      status: audio.status,
      context: audio.contextState,
      level: audio.level(),
    };
  });
  expect(state.status).toBe("running");
  expect(state.context).toBe("running");
  expect(state.level).toBeGreaterThan(0);
  expect(pageErrors).toEqual([]);
});

test("saved audio preference asks for a tap before claiming On", async ({ page }) => {
  const url =
    "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=audio-tap-start";
  await page.goto(url);
  await waitForReady(page);
  await page.evaluate(() => {
    localStorage.setItem(
      "lapster.audio.v1",
      JSON.stringify({ enabled: true, muted: false }),
    );
  });
  await page.reload();
  await waitForReady(page);

  const button = page.locator("#audio-toggle");
  await expect(button).toHaveText("Audio: Tap to start");
  await expect(button).toHaveAttribute("aria-pressed", "false");
  expect(
    await page.evaluate(() => (window as any).__driveAudio?.status),
  ).toBe("off");

  // Open the menu without a pointer gesture so the armed first-gesture start
  // does not race the Audio button click under test.
  await page.evaluate(() => {
    document.querySelector<HTMLDialogElement>("#app-menu")?.showModal();
  });
  await expect(page.locator("#app-menu")).toBeVisible();
  await button.click();
  await page.waitForFunction(
    () => (window as any).__driveAudio?.status === "running",
    undefined,
    { timeout: 10_000 },
  );
  await expect(button).toHaveText("Audio: On");
  await expect(button).toHaveAttribute("aria-pressed", "true");
});
