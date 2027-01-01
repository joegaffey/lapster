import { expect, test } from "@playwright/test";

const waitForReady = (page: import("@playwright/test").Page) =>
  page.waitForFunction(
    () => (window as any).__styleSpikeReady === true || (window as any).__styleSpikeError,
    undefined,
    { timeout: 45_000 },
  );

test("style spike renders a track section with procedural vegetation", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(
    "/web/style-spike/?track=../../fixtures/tracks/drift-sketchfab/pack.sima&quality=high&v=style",
  );
  await waitForReady(page);
  await page.waitForTimeout(1000);

  const state = await page.evaluate(() => {
    const viewer = (window as any).__styleSpike;
    return {
      ready: (window as any).__styleSpikeReady,
      error: (window as any).__styleSpikeError,
      style: JSON.parse(viewer.style_info()),
      debug: JSON.parse(viewer.debug_info()),
      trees: document.querySelector("#trees")?.textContent,
      bushes: document.querySelector("#bushes")?.textContent,
      tier: document.querySelector("#applied-tier")?.textContent,
      status: document.querySelector("#status")?.textContent,
    };
  });

  expect(state.error).toBeUndefined();
  expect(state.ready).toBe(true);
  expect(state.status).toBe("ready");
  expect(state.style.vegetation.trees).toBeGreaterThan(0);
  expect(state.style.vegetation.bushes).toBeGreaterThan(0);
  expect(state.style.vegetation.nearMeshes).toBeGreaterThan(0);
  expect(state.debug.stats.drawCalls).toBeGreaterThan(6);
  expect(state.trees).not.toBe("—");
  expect(state.bushes).not.toBe("—");
  expect(state.tier).toContain("high");
  expect(errors).toEqual([]);
});

test("style spike defaults to skidpad with grass and vegetation", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto("/web/style-spike/?quality=high&v=style-default");
  await waitForReady(page);
  await page.waitForTimeout(500);

  const state = await page.evaluate(() => ({
    track: (document.querySelector("#track-select") as HTMLSelectElement | null)?.value,
    error: (window as any).__styleSpikeError,
    style: JSON.parse((window as any).__styleSpike.style_info()),
    debug: JSON.parse((window as any).__styleSpike.debug_info()),
  }));

  expect(state.track).toBe("skidpad");
  expect(state.error).toBeUndefined();
  expect(state.style.vegetation.trees).toBeGreaterThan(0);
  expect(state.debug.stats.grassBlades).toBeGreaterThan(50_000);
  expect(errors).toEqual([]);
});

test("style spike exposes independent grass, tree, and bush controls", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(
    "/web/style-spike/?quality=medium&grass=40&treeMass=2&bushMass=1&v=style-mass",
  );
  await waitForReady(page);
  await page.waitForTimeout(500);

  const state = await page.evaluate(() => {
    const viewer = (window as any).__styleSpike;
    return {
      error: (window as any).__styleSpikeError,
      style: JSON.parse(viewer.style_info()),
      grassInput: (document.querySelector("#grass-density") as HTMLInputElement | null)?.value,
      treeInput: (document.querySelector("#tree-mass-slider") as HTMLInputElement | null)?.value,
      bushInput: (document.querySelector("#bush-mass-slider") as HTMLInputElement | null)?.value,
      grass: document.querySelector("#grass")?.textContent,
      treeCards: document.querySelector("#tree-cards")?.textContent,
      bushCards: document.querySelector("#bush-cards")?.textContent,
    };
  });

  expect(state.error).toBeUndefined();
  expect(state.grassInput).toBe("40");
  expect(state.treeInput).toBe("2");
  expect(state.bushInput).toBe("1");
  expect(state.style.mass.trees.maxLayers).toBeGreaterThan(0);
  expect(state.style.mass.bushes.maxLayers).toBeGreaterThan(10);
  expect(state.style.treeStyle).toBe("conifer");
  expect(state.style.mass.trees.instances).toBeGreaterThan(0);
  expect(state.style.mass.trees.coniferQuality).toBe("medium");
  expect(state.style.mass.trees.maxDistance).toBeGreaterThan(0);
  expect(state.style.mass.trees.farEnter).toBeGreaterThan(state.style.mass.trees.farExit);
  expect(state.style.mass.trees.activeTrees).toBe(
    state.style.mass.trees.nearTrees + state.style.mass.trees.farTrees,
  );
  expect(state.style.mass.trees.activeInstances).toBe(
    state.style.mass.trees.activeTrees * 2,
  );
  expect(state.style.mass.trees.visibleTriangles).toBe(
    state.style.mass.trees.nearTrees * 4 + state.style.mass.trees.farTrees * 2,
  );
  // Both styles are uploaded; the legacy broadleaf set has more cards per tree.
  expect(state.style.mass.trees.legacyInstances).toBeGreaterThan(
    state.style.mass.trees.instances,
  );
  expect(state.style.mass.bushes.instances).toBeGreaterThan(0);
  expect(state.style.mass.trees.activeInstances).toBeGreaterThan(0);
  expect(state.style.mass.bushes.activeInstances).toBeGreaterThan(0);
  expect(state.treeCards).not.toBe("0");
  expect(state.bushCards).not.toBe("0");
  expect(state.grass).not.toBe("off");
  expect(errors).toEqual([]);
});

test("style spike switches tree style in place", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(
    "/web/style-spike/?quality=medium&treeMass=2&bushMass=0&grass=0&v=style-tree-style",
  );
  await waitForReady(page);
  await page.waitForTimeout(300);

  const initial = await page.evaluate(() => {
    const viewer = (window as any).__styleSpike;
    return {
      select: (document.querySelector("#tree-style-select") as HTMLSelectElement | null)
        ?.value,
      style: JSON.parse(viewer.style_info()),
      camera: JSON.parse(viewer.camera_info()),
    };
  });
  expect(initial.select).toBe("conifer");
  expect(initial.style.treeStyle).toBe("conifer");

  await page.selectOption("#tree-style-select", "legacy");
  await page.waitForTimeout(300);

  const after = await page.evaluate(() => {
    const viewer = (window as any).__styleSpike;
    return {
      select: (document.querySelector("#tree-style-select") as HTMLSelectElement | null)
        ?.value,
      style: JSON.parse(viewer.style_info()),
      camera: JSON.parse(viewer.camera_info()),
      label: document.querySelector("#tree-style")?.textContent,
      cards: document.querySelector("#tree-style-cards")?.textContent,
    };
  });
  expect(after.select).toBe("legacy");
  expect(after.style.treeStyle).toBe("legacy");
  expect(after.label).toBe("legacy");
  expect(after.cards).toBeTruthy();
  // Same layer selection, but the broadleaf card count is larger.
  expect(after.style.mass.trees.activeInstances).toBeGreaterThan(
    initial.style.mass.trees.activeInstances,
  );
  // In-place switch: the camera is untouched.
  expect(after.camera.eye).toEqual(initial.camera.eye);
  expect(after.camera.target).toEqual(initial.camera.target);
  expect(errors).toEqual([]);
});

test("style spike drives in car views and supports camera controls", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(
    "/web/style-spike/?quality=low&treeMass=0&bushMass=0&grass=0&v=style-cameras",
  );
  await waitForReady(page);
  await page.waitForTimeout(500);

  const initial = await page.evaluate(() => {
    const viewer = (window as any).__styleSpike;
    return {
      mode: (document.querySelector("#camera-mode") as HTMLSelectElement | null)?.value,
      car: JSON.parse(viewer.style_car_info()),
      camera: JSON.parse(viewer.camera_info()),
    };
  });
  expect(initial.mode).toBe("orbit");
  expect(initial.car).not.toBeNull();

  await page.selectOption("#camera-mode", "chase");
  await page.evaluate(() => {
    window.dispatchEvent(
      new KeyboardEvent("keydown", { code: "KeyW", key: "w", bubbles: true }),
    );
  });
  await page.waitForTimeout(1600);
  await page.evaluate(() => {
    window.dispatchEvent(
      new KeyboardEvent("keyup", { code: "KeyW", key: "w", bubbles: true }),
    );
  });
  await page.waitForTimeout(300);

  const driven = await page.evaluate(() => {
    const viewer = (window as any).__styleSpike;
    return {
      car: JSON.parse(viewer.style_car_info()),
      speed: document.querySelector("#speed")?.textContent,
      mode: (document.querySelector("#camera-mode") as HTMLSelectElement | null)?.value,
    };
  });
  const distance = Math.hypot(
    driven.car.position[0] - initial.car.position[0],
    driven.car.position[2] - initial.car.position[2],
  );
  expect(driven.mode).toBe("chase");
  expect(distance).toBeGreaterThan(0.01);
  expect(driven.car.speedKph).toBeGreaterThan(0.5);
  expect(driven.speed).not.toBe("0.0 km/h");

  await page.selectOption("#camera-mode", "isometric");
  await page.waitForTimeout(200);
  const iso = await page.evaluate(() => ({
    mode: (document.querySelector("#camera-mode") as HTMLSelectElement | null)?.value,
    camera: JSON.parse((window as any).__styleSpike.camera_info()),
  }));
  expect(iso.mode).toBe("isometric");
  expect(iso.camera.eye[1]).toBeGreaterThan(iso.camera.target[1]);

  await page.selectOption("#camera-mode", "orbit");
  await page.waitForTimeout(200);
  const beforeOrbit = await page.evaluate(() =>
    JSON.parse((window as any).__styleSpike.camera_info()),
  );
  await page.evaluate(() => {
    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        code: "ArrowRight",
        key: "ArrowRight",
        bubbles: true,
      }),
    );
  });
  await page.waitForTimeout(600);
  await page.evaluate(() => {
    window.dispatchEvent(
      new KeyboardEvent("keyup", {
        code: "ArrowRight",
        key: "ArrowRight",
        bubbles: true,
      }),
    );
  });
  await page.waitForTimeout(200);
  const afterOrbit = await page.evaluate(() =>
    JSON.parse((window as any).__styleSpike.camera_info()),
  );
  expect(afterOrbit.eye).not.toEqual(beforeOrbit.eye);
  expect(errors).toEqual([]);
});

test("style spike collapses its panels on mobile", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/web/style-spike/?quality=low&treeMass=0&bushMass=0&grass=0&v=style-mobile-ui");
  await waitForReady(page);
  await page.waitForTimeout(300);

  await expect(page.locator("#hud")).toHaveClass(/hud-collapsed/);
  await expect(page.locator("#panel-toggles")).toBeVisible();
  await expect(page.locator("#controls")).toBeVisible();
  await expect(page.locator("#mobile-info")).toHaveText("Show info");

  await page.click("#mobile-controls");
  await expect(page.locator("#controls")).toBeHidden();
  await expect(page.locator("#mobile-controls")).toHaveText("Show controls");

  await page.click("#mobile-controls");
  await expect(page.locator("#controls")).toBeVisible();
  await expect(page.locator("#mobile-controls")).toHaveText("Hide controls");

  await page.click("#mobile-info");
  await expect(page.locator("#hud")).toBeVisible();
  await expect(page.locator("#mobile-info")).toHaveText("Hide info");
  expect(errors).toEqual([]);
});

test("style spike quality controls drop vegetation tiers", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(
    "/web/style-spike/?quality=high&treeMass=4&bushMass=0&grass=0&v=style-low",
  );
  await waitForReady(page);
  await page.waitForTimeout(500);
  const high = await page.evaluate(() => {
    const style = JSON.parse((window as any).__styleSpike.style_info());
    return {
      tier: document.querySelector("#applied-tier")?.textContent,
      trees: style.mass.trees,
    };
  });
  expect(high.tier).toContain("high");
  expect(high.trees.coniferQuality).toBe("high");
  expect(high.trees.activeInstances).toBeGreaterThan(0);
  expect(high.trees.activeTrees).toBe(high.trees.nearTrees + high.trees.farTrees);
  expect(high.trees.activeInstances).toBe(high.trees.activeTrees * 2);
  expect(high.trees.visibleTriangles).toBe(
    high.trees.nearTrees * 4 + high.trees.farTrees * 2,
  );

  await page.selectOption("#quality-select", "low");
  await page.waitForFunction(
    () => {
      const style = (window as any).__styleSpike?.style_info
        ? JSON.parse((window as any).__styleSpike.style_info())
        : null;
      const trees = style?.mass?.trees;
      return (
        trees?.coniferQuality === "low" &&
        trees.activeInstances > 0 &&
        trees.activeTrees === trees.nearTrees + trees.farTrees &&
        trees.activeInstances === trees.activeTrees * 2
      );
    },
    undefined,
    { timeout: 10_000 },
  );

  const state = await page.evaluate(() => {
    const style = JSON.parse((window as any).__styleSpike.style_info());
    return {
      tier: document.querySelector("#applied-tier")?.textContent,
      trees: style.mass.trees,
      error: (window as any).__styleSpikeError,
      tiersLabel: document.querySelector("#tree-tiers")?.textContent,
    };
  });

  expect(state.error).toBeUndefined();
  expect(state.tier).toContain("low");
  expect(state.trees.coniferQuality).toBe("low");
  // Low quality reduces density, draw distance, and switches to the far
  // single Y-billboard tier earlier; still card-based, never low-poly trees.
  expect(state.trees.activeInstances).toBeGreaterThan(0);
  expect(state.trees.activeInstances).toBeLessThan(high.trees.activeInstances);
  expect(state.trees.coniferActiveLayers).toBeLessThan(high.trees.coniferActiveLayers);
  expect(state.trees.maxDistance).toBeLessThan(high.trees.maxDistance);
  expect(state.trees.farEnter).toBeLessThan(high.trees.farEnter);
  expect(state.trees.activeTrees).toBe(state.trees.nearTrees + state.trees.farTrees);
  expect(state.trees.activeInstances).toBe(state.trees.activeTrees * 2);
  expect(state.trees.visibleTriangles).toBe(
    state.trees.nearTrees * 4 + state.trees.farTrees * 2,
  );
  expect(state.tiersLabel).toContain("near");
  expect(errors).toEqual([]);
});

test("style spike renders on the WebGL2 fallback", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, "gpu", {
      configurable: true,
      get: () => undefined,
    });
  });

  await page.goto(
    "/web/style-spike/?track=../../fixtures/tracks/drift-sketchfab/pack.sima&quality=medium&v=style-webgl2",
  );
  await waitForReady(page);
  await page.waitForTimeout(500);

  const state = await page.evaluate(() => ({
    error: (window as any).__styleSpikeError,
    style: JSON.parse((window as any).__styleSpike.style_info()),
    debug: JSON.parse((window as any).__styleSpike.debug_info()),
    webgl2: Boolean(document.querySelector("#view")?.getContext("webgl2")),
  }));

  expect(state.error).toBeUndefined();
  expect(state.webgl2).toBe(true);
  expect(state.style.vegetation.trees).toBeGreaterThan(0);
  expect(state.debug.stats.grassBlades).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});
