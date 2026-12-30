import { expect, test, type Page } from "@playwright/test";

const TRACK = "../../fixtures/tracks/minimal/pack.sima";
const CAR = "../../fixtures/cars/minimal/pack.sima";

async function waitForDriveReady(page: Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForCalibrationReady(page: Page) {
  await page.waitForFunction(
    () =>
      (window as any).__carCalibrationReady === true ||
      (window as any).__carCalibrationError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForPanelOpen(page: Page) {
  const panel = page.locator("#car-calibration");
  await expect(panel).toHaveClass(/cal-open/);
  // The panel slides in over 180ms; wait for its right edge to settle so
  // pointer coordinates inside the panel are on-screen.
  await expect
    .poll(async () => {
      const box = await panel.boundingBox();
      if (!box) {
        return false;
      }
      const viewportWidth = await page.evaluate(() => window.innerWidth);
      return Math.abs(box.x + box.width - viewportWidth) < 1;
    })
    .toBe(true);
}

async function setInput(page: Page, selector: string, value: number) {
  await page.locator(selector).evaluate((element, next) => {
    const input = element as HTMLInputElement;
    input.value = String(next);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }, value);
}

async function getShot(page: Page, kind: "cockpit" | "bonnet") {
  return page.evaluate((which) => {
    const viewer = (window as any).__carCalibrationViewer;
    return JSON.parse(
      which === "cockpit" ? viewer.cockpit_camera() : viewer.bonnet_camera(),
    );
  }, kind);
}

async function getOrbit(page: Page) {
  return page.evaluate(() =>
    JSON.parse((window as any).__carCalibrationViewer.orbit_camera()),
  );
}

async function getCollisionBox(page: Page) {
  return page.evaluate(() =>
    JSON.parse((window as any).__carCalibrationViewer.collision_box()),
  );
}

async function getDialOffsets(page: Page) {
  return page.evaluate(() =>
    JSON.parse((window as any).__carCalibrationViewer.cockpit_dial_offsets()),
  );
}

async function getCollisionOverlay(page: Page) {
  return page.evaluate(() =>
    JSON.parse((window as any).__carCalibrationViewer.collision_overlay()),
  );
}

async function getSteeringWheel(page: Page) {
  return page.evaluate(() =>
    JSON.parse((window as any).__carCalibrationViewer.steering_wheel()),
  );
}

test("drive no longer hosts the car calibration mode", async ({ page }) => {
  await page.goto(`/web/drive/?calibration=1&track=${TRACK}&car=${CAR}&v=cal-off`);
  await waitForDriveReady(page);
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();
  await expect(page.locator("#car-calibration")).toHaveCount(0);
  await expect(page.locator("#car-calibration-open")).toHaveCount(0);
  expect(await page.evaluate(() => typeof (window as any).__driveCalibration)).toBe(
    "undefined",
  );
  await expect(page.locator("#dev-open")).toHaveCount(0);
});

test("car calibration is not part of the drive dev surface", async ({ page }) => {
  await page.goto(
    `/web/drive/?dev=1&calibration=1&track=${TRACK}&car=${CAR}&v=cal-dev-off`,
  );
  await waitForDriveReady(page);
  await expect(page.locator("#car-calibration")).toHaveCount(0);
  await expect(page.locator("#car-calibration-open")).toHaveCount(0);
  expect(await page.evaluate(() => typeof (window as any).__driveCalibration)).toBe(
    "undefined",
  );

  await page.locator("#dev-open").click();
  await expect(page.locator("#dev-drawer")).toHaveClass(/dev-open/);
  await expect(page.locator("#dev-open-calibration")).toHaveCount(0);
});

test("launcher Tools card opens the standalone Car Calibration tool", async ({
  page,
}) => {
  await page.goto("/");
  const tools = page.locator("details.tools");
  await tools.locator("summary").click();
  expect(await tools.evaluate((element) => (element as HTMLDetailsElement).open)).toBe(true);

  const card = tools.locator("a[data-calibration-link]");
  await expect(card).toHaveCount(1);
  await expect(card).toContainText("Car Calibration");

  const readLink = () =>
    card.evaluate((element) => {
      const url = new URL(element.getAttribute("href") ?? "", window.location.href);
      return {
        pathname: url.pathname,
        calibration: url.searchParams.get("calibration"),
        track: url.searchParams.get("track"),
        category: url.searchParams.get("category"),
        car: url.searchParams.get("car"),
      };
    });

  const link = await readLink();
  expect(link.pathname).toBe("/web/car-calibration/");
  expect(link.calibration).toBeNull();
  expect(link.track).toBeNull();
  expect(link.category).toBe("road");
  expect(link.car).toBe("mazda-rx7");

  await page.locator("#drive-category").selectOption("drift");
  const updated = await readLink();
  expect(updated.pathname).toBe("/web/car-calibration/");
  expect(updated.calibration).toBeNull();
  expect(updated.track).toBeNull();
  expect(updated.category).toBe("drift");
  expect(updated.car).toBe("mazda-rx7-drift");
});

test("car calibration tool edits cameras, dials, collision box, and exports JSON", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto("/web/car-calibration/?category=road&car=skort&v=car-calibration");
  await waitForCalibrationReady(page);
  await waitForPanelOpen(page);
  expect(await page.evaluate(() => (window as any).__carCalibrationError)).toBeUndefined();
  await expect(page).toHaveTitle("Car Calibration");
  await expect(page.locator("#cal-car-name")).toHaveText("Skort");

  // The standalone tool has no Drive dev menu.
  await expect(page.locator("#dev-open")).toHaveCount(0);
  await expect(page.locator("#dev-drawer")).toHaveCount(0);

  const openButton = page.locator("#car-calibration-open");
  await expect(openButton).toHaveAttribute("title", "Open car calibration");
  await expect(openButton).toHaveAttribute("aria-label", "Open car calibration");

  // The panel opens automatically in Orbit mode with the collision debug
  // wireframe enabled.
  const panel = page.locator("#car-calibration");
  await expect(panel).toHaveClass(/cal-open/);
  await expect(panel).toBeVisible();
  await expect(panel.locator(".cal-head h2")).toHaveText("Car calibration");
  expect(await page.evaluate(() => (window as any).__carCalibration.isOpen())).toBe(true);
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(true);
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(false);

  // Collision overlay controls default to wireframe on, fill off.
  const wireframeToggle = page.locator("#cal-collision-wireframe");
  const fillToggle = page.locator("#cal-collision-fill");
  await expect(wireframeToggle).toBeChecked();
  await expect(fillToggle).not.toBeChecked();
  await expect(wireframeToggle).toHaveAttribute("title", /wireframe/i);
  await expect(wireframeToggle).toHaveAttribute("aria-label", /wireframe/i);
  await expect(fillToggle).toHaveAttribute("title", /semi-transparent/i);
  await expect(fillToggle).toHaveAttribute("aria-label", /semi-transparent/i);
  let overlay = await getCollisionOverlay(page);
  expect(overlay.wireframe).toBe(true);
  expect(overlay.fill).toBe(false);

  // Turning the wireframe off updates the tool state and overlay.
  await wireframeToggle.uncheck();
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(false);
  overlay = await getCollisionOverlay(page);
  expect(overlay.wireframe).toBe(false);
  await wireframeToggle.check();
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(true);
  overlay = await getCollisionOverlay(page);
  expect(overlay.wireframe).toBe(true);

  // Semi-transparent fill toggles independently; both can be on at once.
  await fillToggle.check();
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(true);
  overlay = await getCollisionOverlay(page);
  expect(overlay.wireframe).toBe(true);
  expect(overlay.fill).toBe(true);
  expect(overlay.fillAlpha).toBeGreaterThan(0);
  expect(overlay.fillAlpha).toBeLessThan(1);
  await fillToggle.uncheck();
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(false);
  overlay = await getCollisionOverlay(page);
  expect(overlay.fill).toBe(false);

  await expect(page.locator("#car-calibration-close")).toHaveAttribute(
    "aria-label",
    "Close car calibration",
  );
  await expect(page.locator("#car-calibration-close")).toHaveAttribute(
    "title",
    "Close car calibration",
  );

  // Preview defaults to orbit and the viewer accepts the orbit camera mode.
  const modeSelect = page.locator("#cal-camera-mode");
  await expect(modeSelect).toHaveValue("orbit");
  await expect
    .poll(async () =>
      page.evaluate(
        () => JSON.parse((window as any).__carCalibrationViewer.telemetry()).cameraMode,
      ),
    )
    .toBe("orbit");
  await expect(page.locator("#cal-orbit-section")).toBeVisible();
  await expect(page.locator("#cal-orbit-hint")).toContainText(
    "Drag the view to rotate the car",
  );
  const resetButton = page.locator("#cal-orbit-reset");
  await expect(resetButton).toHaveText("Reset view");
  await expect(resetButton).toHaveAttribute("aria-label", "Reset orbit view");
  await expect(resetButton).toHaveAttribute("title", "Reset orbit view");

  const orbitDefaults = { yaw: 2.4, pitch: 0.35, distance: 6.5, targetHeight: 0.7 };
  const initialOrbit = await getOrbit(page);
  expect(initialOrbit.yaw).toBeCloseTo(orbitDefaults.yaw, 4);
  expect(initialOrbit.pitch).toBeCloseTo(orbitDefaults.pitch, 4);
  expect(initialOrbit.distance).toBeCloseTo(orbitDefaults.distance, 4);
  expect(initialOrbit.targetHeight).toBeCloseTo(orbitDefaults.targetHeight, 4);
  for (const [selector, expected] of [
    ["#cal-orbit-yaw", orbitDefaults.yaw],
    ["#cal-orbit-pitch", orbitDefaults.pitch],
    ["#cal-orbit-distance", orbitDefaults.distance],
    ["#cal-orbit-target-height", orbitDefaults.targetHeight],
  ] as Array<[string, number]>) {
    await expect
      .poll(async () => Number(await page.locator(selector).inputValue()))
      .toBeCloseTo(expected, 4);
  }

  // Drag the canvas left of the panel to rotate yaw/pitch live.
  const panelBox = await panel.boundingBox();
  const viewBox = await page.locator("#view").boundingBox();
  expect(panelBox).not.toBeNull();
  expect(viewBox).not.toBeNull();
  const dragX = Math.max(viewBox!.x + 10, Math.min(viewBox!.x + 120, panelBox!.x - 160));
  const dragY = viewBox!.y + viewBox!.height * 0.45;
  await page.mouse.move(dragX, dragY);
  await page.mouse.down();
  await page.mouse.move(dragX + 90, dragY + 40, { steps: 6 });
  await page.mouse.up();
  const dragged = await getOrbit(page);
  expect(Math.abs(dragged.yaw - initialOrbit.yaw)).toBeGreaterThan(0.1);
  expect(Math.abs(dragged.pitch - initialOrbit.pitch)).toBeGreaterThan(0.05);
  await expect
    .poll(async () => Number(await page.locator("#cal-orbit-yaw").inputValue()))
    .toBeCloseTo(dragged.yaw, 3);
  await expect
    .poll(async () => Number(await page.locator("#cal-orbit-pitch").inputValue()))
    .toBeCloseTo(dragged.pitch, 3);

  // Wheel over the canvas zooms distance and updates the numeric input.
  const beforeZoom = await getOrbit(page);
  await page.mouse.move(dragX, dragY);
  await page.mouse.wheel(0, 300);
  await expect
    .poll(async () => (await getOrbit(page)).distance)
    .toBeGreaterThan(beforeZoom.distance);
  const zoomed = await getOrbit(page);
  await expect
    .poll(async () => Number(await page.locator("#cal-orbit-distance").inputValue()))
    .toBeCloseTo(zoomed.distance, 2);

  // Numeric orbit inputs live-apply.
  await setInput(page, "#cal-orbit-target-height", 1.15);
  await expect
    .poll(async () => (await getOrbit(page)).targetHeight)
    .toBeCloseTo(1.15, 4);
  await setInput(page, "#cal-orbit-yaw", 1.3);
  await expect
    .poll(async () => (await getOrbit(page)).yaw)
    .toBeCloseTo(1.3, 4);

  // Reset view restores the orbit defaults.
  await resetButton.click();
  const resetOrbit = await getOrbit(page);
  expect(resetOrbit.yaw).toBeCloseTo(orbitDefaults.yaw, 4);
  expect(resetOrbit.pitch).toBeCloseTo(orbitDefaults.pitch, 4);
  expect(resetOrbit.distance).toBeCloseTo(orbitDefaults.distance, 4);
  expect(resetOrbit.targetHeight).toBeCloseTo(orbitDefaults.targetHeight, 4);
  await expect
    .poll(async () => Number(await page.locator("#cal-orbit-yaw").inputValue()))
    .toBeCloseTo(orbitDefaults.yaw, 4);

  // Closing while orbit is active restores the normal Drive camera mode (chase)
  // and disables the collision wireframe and fill overlays.
  await fillToggle.check();
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(true);
  await page.locator("#car-calibration-close").click();
  await expect(panel).not.toHaveClass(/cal-open/);
  await expect
    .poll(async () =>
      page.evaluate(
        () => JSON.parse((window as any).__carCalibrationViewer.telemetry()).cameraMode,
      ),
    )
    .toBe("chase");
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(false);
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(false);
  overlay = await getCollisionOverlay(page);
  expect(overlay.wireframe).toBe(false);
  expect(overlay.fill).toBe(false);
  await expect(wireframeToggle).not.toBeChecked();
  await expect(fillToggle).not.toBeChecked();
  expect(await page.evaluate(() => (window as any).__carCalibration.isOpen())).toBe(false);
  await expect(openButton).toBeVisible();
  await openButton.click();
  await waitForPanelOpen(page);
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(true);
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(false);
  overlay = await getCollisionOverlay(page);
  expect(overlay.wireframe).toBe(true);
  expect(overlay.fill).toBe(false);
  await expect(wireframeToggle).toBeChecked();
  await expect(fillToggle).not.toBeChecked();
  await expect(modeSelect).toHaveValue("orbit");
  await expect
    .poll(async () =>
      page.evaluate(
        () => JSON.parse((window as any).__carCalibrationViewer.telemetry()).cameraMode,
      ),
    )
    .toBe("orbit");

  // Camera mode preview uses the existing camera mode switch.
  await page.locator("#cal-camera-mode").selectOption("cockpit");
  await expect(page.locator("#cal-orbit-section")).toBeHidden();
  await expect
    .poll(async () =>
      page.evaluate(
        () => JSON.parse((window as any).__carCalibrationViewer.telemetry()).cameraMode,
      ),
    )
    .toBe("cockpit");

  // Cockpit camera live edits and inline validation.
  await setInput(page, "#cal-cockpit-fov-y", 0);
  await expect(page.locator("#cal-cockpit-error")).toContainText("positive");
  const cockpitInputs: Array<[string, number]> = [
    ["#cal-cockpit-eye-x", 0.11],
    ["#cal-cockpit-eye-y", 1.07],
    ["#cal-cockpit-eye-z", 0.22],
    ["#cal-cockpit-target-x", 0.04],
    ["#cal-cockpit-target-y", 0.97],
    ["#cal-cockpit-target-z", -18.5],
    ["#cal-cockpit-fov-y", 0.94],
  ];
  for (const [selector, value] of cockpitInputs) {
    await setInput(page, selector, value);
  }
  await expect(page.locator("#cal-cockpit-error")).toHaveText("");
  const cockpit = await getShot(page, "cockpit");
  expect(cockpit.eye[0]).toBeCloseTo(0.11, 4);
  expect(cockpit.eye[1]).toBeCloseTo(1.07, 4);
  expect(cockpit.eye[2]).toBeCloseTo(0.22, 4);
  expect(cockpit.target[0]).toBeCloseTo(0.04, 4);
  expect(cockpit.target[1]).toBeCloseTo(0.97, 4);
  expect(cockpit.target[2]).toBeCloseTo(-18.5, 3);
  expect(cockpit.fovY).toBeCloseTo(0.94, 4);

  // Bonnet camera live edits.
  const bonnetInputs: Array<[string, number]> = [
    ["#cal-bonnet-eye-x", 0.02],
    ["#cal-bonnet-eye-y", 1.02],
    ["#cal-bonnet-eye-z", -0.45],
    ["#cal-bonnet-target-x", 0.01],
    ["#cal-bonnet-target-y", 0.9],
    ["#cal-bonnet-target-z", -19.25],
    ["#cal-bonnet-fov-y", 0.88],
  ];
  for (const [selector, value] of bonnetInputs) {
    await setInput(page, selector, value);
  }
  await expect(page.locator("#cal-bonnet-error")).toHaveText("");
  const bonnet = await getShot(page, "bonnet");
  expect(bonnet.eye[0]).toBeCloseTo(0.02, 4);
  expect(bonnet.eye[1]).toBeCloseTo(1.02, 4);
  expect(bonnet.eye[2]).toBeCloseTo(-0.45, 4);
  expect(bonnet.target[0]).toBeCloseTo(0.01, 4);
  expect(bonnet.target[1]).toBeCloseTo(0.9, 4);
  expect(bonnet.target[2]).toBeCloseTo(-19.25, 3);
  expect(bonnet.fovY).toBeCloseTo(0.88, 4);

  // Dial offsets.
  const dialInputs: Array<[string, number]> = [
    ["#cal-dash-speed-x", 0.025],
    ["#cal-dash-speed-y", -0.01],
    ["#cal-dash-speed-z", 0.005],
    ["#cal-dash-rpm-x", -0.002],
    ["#cal-dash-rpm-y", -0.035],
    ["#cal-dash-rpm-z", -0.012],
    ["#cal-dash-gear-y", 0.004],
    ["#cal-dash-gear-z", 0.018],
  ];
  for (const [selector, value] of dialInputs) {
    await setInput(page, selector, value);
  }
  await expect(page.locator("#cal-dash-error")).toHaveText("");
  const dials = await getDialOffsets(page);
  expect(dials.speed[0]).toBeCloseTo(0.025, 4);
  expect(dials.speed[1]).toBeCloseTo(-0.01, 4);
  expect(dials.speed[2]).toBeCloseTo(0.005, 4);
  expect(dials.rpm[0]).toBeCloseTo(-0.002, 4);
  expect(dials.rpm[1]).toBeCloseTo(-0.035, 4);
  expect(dials.rpm[2]).toBeCloseTo(-0.012, 4);
  expect(dials.gear[0]).toBeCloseTo(0, 4);
  expect(dials.gear[1]).toBeCloseTo(0.004, 4);
  expect(dials.gear[2]).toBeCloseTo(0.018, 4);

  // Collision box: numeric inputs seeded from viewer.
  const initialBox = await getCollisionBox(page);
  await expect
    .poll(async () =>
      Number(await page.locator("#cal-collision-half-width").inputValue()),
    )
    .toBeCloseTo(initialBox.halfWidth, 4);
  await expect
    .poll(async () =>
      Number(await page.locator("#cal-collision-half-length").inputValue()),
    )
    .toBeCloseTo(initialBox.halfLength, 4);

  // Drag the pad body to move the centre.
  const body = page.locator("#cal-collision-body");
  await body.scrollIntoViewIfNeeded();
  const bodyBox = await body.boundingBox();
  expect(bodyBox).not.toBeNull();
  const bodyStartX = bodyBox!.x + bodyBox!.width / 2;
  const bodyStartY = bodyBox!.y + bodyBox!.height / 2;
  await page.mouse.move(bodyStartX, bodyStartY);
  await page.mouse.down();
  await page.mouse.move(bodyStartX + 30, bodyStartY + 24, { steps: 4 });
  await page.mouse.up();
  const movedBox = await getCollisionBox(page);
  expect(Math.abs(movedBox.centerX - initialBox.centerX)).toBeGreaterThan(0.1);
  expect(Math.abs(movedBox.centerZ - initialBox.centerZ)).toBeGreaterThan(0.1);
  expect(movedBox.centerX).toBeGreaterThan(initialBox.centerX);
  expect(movedBox.centerZ).toBeGreaterThan(initialBox.centerZ);
  await expect
    .poll(async () =>
      Number(await page.locator("#cal-collision-center-x").inputValue()),
    )
    .toBeCloseTo(movedBox.centerX, 3);
  await expect
    .poll(async () =>
      Number(await page.locator("#cal-collision-center-z").inputValue()),
    )
    .toBeCloseTo(movedBox.centerZ, 3);

  // Drag the south-east corner handle to resize both half extents.
  const handle = page.locator("#cal-collision-handle-se");
  await handle.scrollIntoViewIfNeeded();
  const handleBox = await handle.boundingBox();
  expect(handleBox).not.toBeNull();
  const handleStartX = handleBox!.x + handleBox!.width / 2;
  const handleStartY = handleBox!.y + handleBox!.height / 2;
  await page.mouse.move(handleStartX, handleStartY);
  await page.mouse.down();
  await page.mouse.move(handleStartX + 26, handleStartY + 20, { steps: 4 });
  await page.mouse.up();
  const resizedBox = await getCollisionBox(page);
  expect(resizedBox.halfWidth).toBeGreaterThan(movedBox.halfWidth);
  expect(resizedBox.halfLength).toBeGreaterThan(movedBox.halfLength);
  const collisionInputs = {
    half_width: Number(await page.locator("#cal-collision-half-width").inputValue()),
    half_length: Number(await page.locator("#cal-collision-half-length").inputValue()),
    center_x: Number(await page.locator("#cal-collision-center-x").inputValue()),
    center_z: Number(await page.locator("#cal-collision-center-z").inputValue()),
  };
  expect(collisionInputs.half_width).toBeCloseTo(resizedBox.halfWidth, 3);
  expect(collisionInputs.half_length).toBeCloseTo(resizedBox.halfLength, 3);
  expect(collisionInputs.center_x).toBeCloseTo(resizedBox.centerX, 3);
  expect(collisionInputs.center_z).toBeCloseTo(resizedBox.centerZ, 3);
  await expect(page.locator("#cal-collision-error")).toHaveText("");
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(true);

  // Steering wheel section: seeded from the viewer, live edits, validation.
  await expect(
    page.locator("#car-calibration h3").filter({ hasText: "Steering wheel" }),
  ).toHaveCount(1);
  const initialSteering = await getSteeringWheel(page);
  expect(initialSteering.position).toHaveLength(3);
  expect(initialSteering.rotationDeg).toHaveLength(3);
  expect(initialSteering.scale).toBeGreaterThan(0);
  await expect
    .poll(async () => Number(await page.locator("#cal-steering-position-x").inputValue()))
    .toBeCloseTo(initialSteering.position[0], 3);
  await expect
    .poll(async () => Number(await page.locator("#cal-steering-scale").inputValue()))
    .toBeCloseTo(initialSteering.scale, 3);

  // Non-positive scale is rejected with the inline error and no viewer change.
  await setInput(page, "#cal-steering-scale", 0);
  await expect(page.locator("#cal-steering-error")).toContainText("positive");
  const rejected = await getSteeringWheel(page);
  expect(rejected.scale).toBeCloseTo(initialSteering.scale, 4);

  // Edit position, rotation, and uniform scale live.
  const steeringInputs: Array<[string, number]> = [
    ["#cal-steering-position-x", -0.35],
    ["#cal-steering-position-y", 0.82],
    ["#cal-steering-position-z", -0.18],
    ["#cal-steering-rotation-x", 10],
    ["#cal-steering-rotation-y", 90],
    ["#cal-steering-rotation-z", 20],
    ["#cal-steering-scale", 0.8],
  ];
  for (const [selector, value] of steeringInputs) {
    await setInput(page, selector, value);
  }
  await expect(page.locator("#cal-steering-error")).toHaveText("");
  const steering = await getSteeringWheel(page);
  expect(steering.position[0]).toBeCloseTo(-0.35, 4);
  expect(steering.position[1]).toBeCloseTo(0.82, 4);
  expect(steering.position[2]).toBeCloseTo(-0.18, 4);
  expect(steering.rotationDeg[0]).toBeCloseTo(10, 4);
  expect(steering.rotationDeg[1]).toBeCloseTo(90, 4);
  expect(steering.rotationDeg[2]).toBeCloseTo(20, 4);
  expect(steering.scale).toBeCloseTo(0.8, 4);

  // Export JSON uses the contract snake_case shape and matches live viewer values.
  const exported = await page.evaluate(() =>
    (window as any).__carCalibration.exportCalibration(),
  );
  const parsed = JSON.parse(exported);
  expect(Object.keys(parsed).sort()).toEqual([
    "bonnet_camera",
    "cockpit_camera",
    "collision_box",
    "dash",
    "steering_wheel",
  ]);
  expect(parsed.cockpit_camera.eye[0]).toBeCloseTo(0.11, 4);
  expect(parsed.cockpit_camera.fov_y).toBeCloseTo(0.94, 4);
  expect(parsed.bonnet_camera.eye[1]).toBeCloseTo(1.02, 4);
  expect(parsed.bonnet_camera.fov_y).toBeCloseTo(0.88, 4);
  expect(parsed.dash.speed[0]).toBeCloseTo(0.025, 4);
  expect(parsed.dash.rpm[1]).toBeCloseTo(-0.035, 4);
  expect(parsed.dash.gear[2]).toBeCloseTo(0.018, 4);
  expect(parsed.collision_box.half_width).toBeCloseTo(resizedBox.halfWidth, 3);
  expect(parsed.collision_box.half_length).toBeCloseTo(resizedBox.halfLength, 3);
  expect(parsed.collision_box.center_x).toBeCloseTo(resizedBox.centerX, 3);
  expect(parsed.collision_box.center_z).toBeCloseTo(resizedBox.centerZ, 3);
  expect(parsed.collision_box).not.toHaveProperty("halfWidth");
  expect(parsed.steering_wheel.position[0]).toBeCloseTo(-0.35, 4);
  expect(parsed.steering_wheel.position[1]).toBeCloseTo(0.82, 4);
  expect(parsed.steering_wheel.position[2]).toBeCloseTo(-0.18, 4);
  expect(parsed.steering_wheel.rotation_deg[0]).toBeCloseTo(10, 4);
  expect(parsed.steering_wheel.rotation_deg[1]).toBeCloseTo(90, 4);
  expect(parsed.steering_wheel.rotation_deg[2]).toBeCloseTo(20, 4);
  expect(parsed.steering_wheel.scale).toBeCloseTo(0.8, 4);
  expect(parsed.steering_wheel).not.toHaveProperty("rotationDeg");
  expect(await page.locator("#car-calibration-export").inputValue()).toBe(exported);

  // Exposed API surface.
  expect(await page.evaluate(() => (window as any).__carCalibration.isOpen())).toBe(true);
  expect(
    await page.evaluate(() => typeof (window as any).__carCalibration.open),
  ).toBe("function");
  expect(
    await page.evaluate(() => typeof (window as any).__carCalibration.collisionFillEnabled),
  ).toBe("function");

  // Reopening the panel reads the current steering wheel values from the viewer.
  await page.locator("#car-calibration-close").click();
  await page.evaluate(() =>
    (window as any).__carCalibrationViewer.set_steering_wheel(
      [0.12, 0.55, -0.25],
      [5, 15, 25],
      1.2,
    ),
  );
  await page.evaluate(() => (window as any).__carCalibration.open());
  await waitForPanelOpen(page);
  await expect
    .poll(async () => Number(await page.locator("#cal-steering-position-x").inputValue()))
    .toBeCloseTo(0.12, 4);
  await expect
    .poll(async () => Number(await page.locator("#cal-steering-rotation-y").inputValue()))
    .toBeCloseTo(15, 4);
  await expect
    .poll(async () => Number(await page.locator("#cal-steering-scale").inputValue()))
    .toBeCloseTo(1.2, 4);
  await page.locator("#car-calibration-close").click();
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionDebugEnabled()),
  ).toBe(false);
  expect(
    await page.evaluate(() => (window as any).__carCalibration.collisionFillEnabled()),
  ).toBe(false);
  expect(await page.evaluate(() => (window as any).__carCalibration.isOpen())).toBe(false);

  expect(pageErrors).toEqual([]);
});
