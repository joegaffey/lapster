import { expect, test } from "@playwright/test";

const LOOP_SPLINE_TRACK = "../../fixtures/tracks/loop-spline-point-terrain/pack.sima";
const SKIDPAD_TRACK = "../../fixtures/tracks/skidpad05/pack.sima";
const MINIMAL_CAR = "../../fixtures/cars/minimal/pack.sima";

async function waitForDriveReady(page: import("@playwright/test").Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 60_000 },
  );
}

async function driveState(page: import("@playwright/test").Page) {
  return page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    const info = JSON.parse(viewer.info());
    return {
      error: (window as any).__driveViewerError,
      status: document.querySelector("#status")?.textContent,
      telemetry: JSON.parse(viewer.telemetry()),
      tree: JSON.parse(viewer.tree_info()),
      treeModeDebug: info.treeMode,
      authoredTreesDebug: info.authoredTrees,
      meshNames: (info.meshes ?? []).map((mesh: { name: string }) => mesh.name),
    };
  });
}

function watchErrors(page: import("@playwright/test").Page): string[] {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(`pageerror: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
  return errors;
}

test("drive default renders authored Klamtii card trees on Loop Spline", async ({ page }) => {
  const errors = watchErrors(page);
  await page.goto(`/web/drive/?track=${LOOP_SPLINE_TRACK}&v=drive-authored-trees`);
  await page.bringToFront();
  await waitForDriveReady(page);
  await page.waitForTimeout(800);
  const state = await driveState(page);

  expect(state.error).toBeUndefined();
  expect(state.status).toBe("ready");
  expect(state.telemetry.track).toBe("loop-spline-point-terrain");
  expect(state.treeModeDebug).toBe("authored");
  expect(state.authoredTreesDebug).toBe(702);
  expect(state.tree.mode).toBe("authored");
  expect(state.tree.treeMode).toBe("authored");
  expect(state.tree.treeStyle).toBe("conifer");
  expect(state.tree.authoredTrees).toBe(702);
  expect(state.tree.authoredCards).toBe(1404);
  expect(state.tree.legacyStaticTreeMeshes).toBe(0);
  expect(state.tree.mass.instances).toBe(1404);
  expect(state.tree.mass.activeInstances).toBeGreaterThan(0);
  expect(state.tree.mass.activeTrees).toBe(702);
  expect(state.tree.mass.activeTrees).toBe(
    state.tree.mass.nearTrees + state.tree.mass.farTrees,
  );
  expect(state.tree.mass.activeInstances).toBe(state.tree.mass.activeTrees * 2);
  expect(state.tree.mass.visibleTriangles).toBe(
    state.tree.mass.nearTrees * 4 + state.tree.mass.farTrees * 2,
  );
  expect(state.tree.propTreeMeshesOmitted).toBe(0);
  // Authored card trees replace the old 3D tree visuals; the synthetic
  // placement mesh is never drawable.
  expect(state.meshNames.some((name: string) => name.startsWith("prop_tree_"))).toBe(false);
  expect(state.meshNames).not.toContain("tree_placements");
  expect(
    state.meshNames.some(
      (name: string) => name.startsWith("style-foliage-") || name.startsWith("style-trunks-"),
    ),
  ).toBe(false);
  expect(errors).toEqual([]);
});

test("drive trees=conifer uses authored placements and falls back procedurally", async ({
  page,
}) => {
  const errors = watchErrors(page);

  // Authored placements take precedence on Loop Spline: no procedural trees
  // are added on top of the 702 authored trees.
  await page.goto(`/web/drive/?track=${LOOP_SPLINE_TRACK}&trees=conifer&v=drive-conifer-authored`);
  await page.bringToFront();
  await waitForDriveReady(page);
  await page.waitForTimeout(500);
  const authored = await driveState(page);
  expect(authored.error).toBeUndefined();
  expect(authored.status).toBe("ready");
  expect(authored.treeModeDebug).toBe("authored");
  expect(authored.tree.mode).toBe("authored");
  expect(authored.tree.authoredTrees).toBe(702);
  expect(authored.tree.authoredCards).toBe(1404);
  expect(authored.tree.mass.instances).toBe(1404);
  expect(authored.tree.mass.activeTrees).toBe(702);
  expect(authored.tree.legacyStaticTreeMeshes).toBe(0);
  expect(
    authored.meshNames.some((name: string) => name.startsWith("prop_tree_")),
  ).toBe(false);
  expect(
    authored.meshNames.some(
      (name: string) => name.startsWith("style-foliage-") || name.startsWith("style-trunks-"),
    ),
  ).toBe(false);
  expect(errors).toEqual([]);

  // Tracks without authored placements use the procedural Klamtii conifer
  // mass; low quality reduces density/distance and stays card-based.
  await page.goto(
    `/web/drive/?track=${SKIDPAD_TRACK}&car=${MINIMAL_CAR}&trees=conifer&treeMass=4&treeQuality=medium&v=drive-conifer-procedural`,
  );
  await page.bringToFront();
  await waitForDriveReady(page);
  await page.waitForTimeout(500);
  const procedural = await driveState(page);
  expect(procedural.error).toBeUndefined();
  expect(procedural.status).toBe("ready");
  expect(procedural.treeModeDebug).toBe("conifer");
  expect(procedural.tree.mode).toBe("conifer");
  expect(procedural.tree.treeStyle).toBe("conifer");
  expect(procedural.tree.authoredTrees).toBe(0);
  expect(procedural.tree.coniferQuality).toBe("medium");
  expect(procedural.tree.mass.maxLayers).toBeGreaterThan(0);
  expect(procedural.tree.mass.instances).toBeGreaterThan(0);
  expect(procedural.tree.mass.activeTrees).toBeGreaterThan(0);
  expect(procedural.tree.mass.activeTrees).toBe(
    procedural.tree.mass.nearTrees + procedural.tree.mass.farTrees,
  );
  expect(procedural.tree.mass.activeInstances).toBe(
    procedural.tree.mass.activeTrees * 2,
  );
  expect(procedural.tree.mass.visibleTriangles).toBe(
    procedural.tree.mass.nearTrees * 4 + procedural.tree.mass.farTrees * 2,
  );

  await page.evaluate(() => (window as any).__driveViewer.set_vegetation_tier("low"));
  const low = await driveState(page);
  expect(low.tree.coniferQuality).toBe("low");
  expect(low.tree.maxDistance).toBeLessThan(procedural.tree.maxDistance);
  expect(low.tree.farEnter).toBeLessThan(procedural.tree.farEnter);
  expect(low.tree.mass.activeInstances).toBeGreaterThan(0);
  expect(low.tree.mass.activeInstances).toBeLessThan(
    procedural.tree.mass.activeInstances,
  );
  expect(low.tree.mass.activeTrees).toBe(
    low.tree.mass.nearTrees + low.tree.mass.farTrees,
  );
  expect(low.tree.mass.activeInstances).toBe(low.tree.mass.activeTrees * 2);
  expect(errors).toEqual([]);
});

test("drive legacy trees mode and detail semantics remain intact", async ({ page }) => {
  const errors = watchErrors(page);

  await page.goto(
    `/web/drive/?track=${SKIDPAD_TRACK}&car=${MINIMAL_CAR}&v=drive-legacy-trees`,
  );
  await page.bringToFront();
  await waitForDriveReady(page);
  await page.waitForTimeout(300);
  const legacy = await driveState(page);
  expect(legacy.error).toBeUndefined();
  expect(legacy.status).toBe("ready");
  expect(legacy.treeModeDebug).toBe("legacy");
  expect(legacy.tree.mode).toBe("legacy");
  expect(legacy.tree.treeStyle).toBe("legacy");
  expect(legacy.tree.propTreeMeshesOmitted).toBe(0);
  expect(legacy.tree.legacyStaticTreeMeshes).toBe(0);
  expect(legacy.tree.mass.activeInstances).toBe(0);
  expect(await page.evaluate(() => (window as any).__driveViewer.tree_detail())).toBe("high");

  await page.goto(
    `/web/drive/?track=${SKIDPAD_TRACK}&car=${MINIMAL_CAR}&trees=cards&v=drive-legacy-detail`,
  );
  await page.bringToFront();
  await waitForDriveReady(page);
  await page.waitForTimeout(300);
  const cards = await driveState(page);
  expect(cards.error).toBeUndefined();
  expect(cards.status).toBe("ready");
  expect(cards.treeModeDebug).toBe("legacy");
  expect(cards.tree.mode).toBe("legacy");
  expect(await page.evaluate(() => (window as any).__driveViewer.tree_detail())).toBe("cards");
  expect(errors).toEqual([]);
});
