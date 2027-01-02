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
    "lancia-delta-evo2",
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

type LayoutBox = {
  left: number;
  right: number;
  top: number;
  bottom: number;
  width: number;
  height: number;
};

function sharesRow(a: LayoutBox, b: LayoutBox) {
  return a.top < b.bottom - 1 && b.top < a.bottom - 1;
}

function sideBySide(a: LayoutBox, b: LayoutBox) {
  return (
    sharesRow(a, b) && (a.right <= b.left + 1 || b.right <= a.left + 1)
  );
}

function countPairs(
  items: LayoutBox[],
  predicate: (a: LayoutBox, b: LayoutBox) => boolean,
) {
  let count = 0;
  for (let i = 0; i < items.length; i += 1) {
    for (let j = i + 1; j < items.length; j += 1) {
      if (predicate(items[i], items[j])) count += 1;
    }
  }
  return count;
}

function orderKey(item: { kind: string; controlId: string | null }) {
  return item.kind === "field" ? item.controlId : item.kind;
}

function assertCompactHeaderButton(
  form: LayoutBox,
  header: {
    head: LayoutBox;
    title: LayoutBox;
    button: LayoutBox;
    note: LayoutBox | null;
  },
) {
  expect(sharesRow(header.button, header.title)).toBe(true);
  expect(header.button.left).toBeGreaterThanOrEqual(header.title.right - 1);
  expect(header.button.right).toBeLessThanOrEqual(header.head.right + 1);
  expect(header.button.left).toBeGreaterThanOrEqual(header.head.left - 1);
  expect(header.button.width).toBeLessThan(120);
  expect(header.button.width).toBeLessThan(form.width - 34);
  expect(header.button.height).toBeLessThanOrEqual(40);
  if (header.note) {
    expect(sharesRow(header.note, header.title)).toBe(true);
    expect(sharesRow(header.note, header.button)).toBe(true);
    expect(header.note.left).toBeGreaterThanOrEqual(header.title.right - 1);
    expect(header.note.right).toBeLessThanOrEqual(header.button.left + 1);
  }
}

function assertThreeColumnLayout(
  layout: Awaited<ReturnType<typeof readLauncherLayout>>,
) {
  expect(layout.overflow).toBe(false);
  expect(layout.drive.bottom).toBeLessThanOrEqual(layout.race.top + 1);
  expect(Math.abs(layout.drive.left - layout.race.left)).toBeLessThanOrEqual(2);
  expect(Math.abs(layout.drive.width - layout.race.width)).toBeLessThanOrEqual(2);

  for (const [form, header] of [
    [layout.drive, layout.driveHeader],
    [layout.race, layout.raceHeader],
  ] as const) {
    expect(header.head.left).toBeGreaterThanOrEqual(form.left);
    expect(header.head.right).toBeLessThanOrEqual(form.right);
    expect(header.head.width).toBeGreaterThanOrEqual(form.width - 40);
    assertCompactHeaderButton(form, header);
  }

  expect(layout.driveItems.map(orderKey)).toEqual([
    "drive-category",
    "car",
    "drive-track",
  ]);
  expect(layout.raceItems.map(orderKey)).toEqual([
    "race-category",
    "car",
    "race-track",
    "race-laps",
    "race-ai",
    "race-opponents",
  ]);

  const driveRow = layout.driveItems;
  const raceRow1 = layout.raceItems.slice(0, 3);
  const raceRow2 = layout.raceItems.slice(3, 6);
  for (const row of [driveRow, raceRow1, raceRow2]) {
    expect(row).toHaveLength(3);
    expect(countPairs(row, sideBySide)).toBe(3);
    for (const item of row) {
      expect(Math.abs(item.width - row[0].width)).toBeLessThanOrEqual(2);
    }
  }

  // Shared fields align in the same three columns across both cards.
  for (const index of [0, 1, 2]) {
    expect(
      Math.abs(driveRow[index].left - raceRow1[index].left),
    ).toBeLessThanOrEqual(2);
    expect(
      Math.abs(driveRow[index].width - raceRow1[index].width),
    ).toBeLessThanOrEqual(2);
    // Race row 2 sits in the same columns as row 1.
    expect(
      Math.abs(raceRow2[index].left - raceRow1[index].left),
    ).toBeLessThanOrEqual(2);
    expect(
      Math.abs(raceRow2[index].width - raceRow1[index].width),
    ).toBeLessThanOrEqual(2);
  }
  const raceRow1Bottom = Math.max(...raceRow1.map((item) => item.bottom));
  expect(raceRow2[0].top).toBeGreaterThanOrEqual(raceRow1Bottom - 1);
}

async function readLauncherLayout(page: import("@playwright/test").Page) {
  return page.evaluate(() => {
    const toRect = (el: Element) => {
      const r = el.getBoundingClientRect();
      return {
        left: r.left,
        right: r.right,
        top: r.top,
        bottom: r.bottom,
        width: r.width,
        height: r.height,
      };
    };
    const driveForm = document.querySelector("#drive-form")!;
    const raceForm = document.querySelector("#race-form")!;
    const collect = (form: Element) =>
      Array.from(form.querySelectorAll(".field, .car-summary")).map((el) => {
        const r = el.getBoundingClientRect();
        const control = el.querySelector("select");
        return {
          left: r.left,
          right: r.right,
          top: r.top,
          bottom: r.bottom,
          width: r.width,
          height: r.height,
          kind: el.matches(".car-summary") ? "car" : "field",
          controlId: control?.id ?? null,
        };
      });
    const readHeader = (form: Element) => {
      const head = form.querySelector(".panel-head")!;
      const title = head.querySelector("h2")!;
      const button = head.querySelector("button.primary")!;
      const note = head.querySelector(".panel-note");
      return {
        head: toRect(head),
        title: toRect(title),
        button: toRect(button),
        note: note ? toRect(note) : null,
      };
    };
    return {
      drive: toRect(driveForm),
      race: toRect(raceForm),
      driveHeader: readHeader(driveForm),
      raceHeader: readHeader(raceForm),
      driveItems: collect(driveForm),
      raceItems: collect(raceForm),
      overflow:
        document.documentElement.scrollWidth >
        document.documentElement.clientWidth,
    };
  });
}

test("launcher stacks cards vertically and uses three-column rows on wide screens", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  assertThreeColumnLayout(await readLauncherLayout(page));
});

test("launcher keeps the single-column mobile layout on narrow screens", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");

  const layout = await readLauncherLayout(page);
  expect(layout.overflow).toBe(false);
  expect(layout.drive.bottom).toBeLessThanOrEqual(layout.race.top + 1);
  expect(Math.abs(layout.drive.left - layout.race.left)).toBeLessThanOrEqual(2);
  expect(Math.abs(layout.drive.width - layout.race.width)).toBeLessThanOrEqual(2);

  for (const [form, items, header] of [
    [layout.drive, layout.driveItems, layout.driveHeader],
    [layout.race, layout.raceItems, layout.raceHeader],
  ] as const) {
    // Each field and car summary is full-width and in one column.
    for (const item of items) {
      expect(Math.abs(item.left - (form.left + 17))).toBeLessThanOrEqual(2);
      expect(Math.abs(item.width - (form.width - 34))).toBeLessThanOrEqual(2);
    }
    // Items are stacked vertically in DOM order.
    for (let i = 1; i < items.length; i += 1) {
      expect(items[i].top).toBeGreaterThanOrEqual(items[i - 1].bottom - 1);
    }
    // No item sits side by side with another.
    expect(countPairs([...items], sideBySide)).toBe(0);
    // Go button stays compact on the title line, above the fields.
    assertCompactHeaderButton(form, header);
    expect(header.button.bottom).toBeLessThanOrEqual(items[0].top + 1);
    expect(header.button.width).toBeLessThan(form.width - 34);
  }
});

test("launcher stacks vertically with three-column rows on tablet widths", async ({
  page,
}) => {
  await page.setViewportSize({ width: 768, height: 1024 });
  await page.goto("/");
  assertThreeColumnLayout(await readLauncherLayout(page));

  await page.setViewportSize({ width: 720, height: 1024 });
  assertThreeColumnLayout(await readLauncherLayout(page));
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
