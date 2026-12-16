import { expect, test, type Page } from "@playwright/test";
import { clickMenuControl, closeMenu, openMenu } from "./menu-helpers";

async function waitForDrive(page: Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForGarage(page: Page) {
  await page.waitForFunction(
    () => (window as any).__garageViewerReady === true || (window as any).__garageViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForTrack(page: Page) {
  await page.waitForFunction(
    () => (window as any).__trackViewerReady === true || (window as any).__trackViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

test.describe("drive app menu", () => {
  test.use({ viewport: { width: 1280, height: 720 } });

  test("collapses the toolbar and runs menu actions", async ({ page }) => {
    await page.goto(
      "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=menu-desktop",
    );
    await waitForDrive(page);

    const visibleChildren = await page.evaluate(() =>
      Array.from(document.querySelectorAll("#viewer-controls > *"))
        .filter((element) => (element as HTMLElement).getClientRects().length > 0)
        .map((element) => (element as HTMLElement).id),
    );
    expect(visibleChildren).toEqual(["menu-open"]);

    await openMenu(page);
    await expect(page.locator("#app-menu")).toBeVisible();
    for (const selector of [
      "#assists-open",
      "#setup-open",
      "#hud-toggle",
      "#camera-mode",
      "#body-toggle",
      "#audio-toggle",
      "#reset",
    ]) {
      await expect(page.locator(selector)).toBeVisible();
    }

    await clickMenuControl(page, "#assists-open");
    await expect(page.locator("#app-menu")).toBeHidden();
    await expect(page.locator("#assists-dialog")).toHaveAttribute("open", "");
    await page.locator("#assists-close").click();
    await expect(page.locator("#assists-dialog")).toBeHidden();

    await clickMenuControl(page, "#setup-open");
    await expect(page.locator("#app-menu")).toBeHidden();
    await expect(page.locator("#car-setup-dialog")).toHaveAttribute("open", "");
    await page.locator("#car-setup-close").click();
    await expect(page.locator("#car-setup-dialog")).toBeHidden();

    await clickMenuControl(page, "#hud-toggle");
    await expect(page.locator("#app-menu")).toBeHidden();
    await expect(page.locator("#hud")).not.toHaveClass(/hud-collapsed/);
    await expect(page.locator("#speed")).toBeVisible();

    await openMenu(page);
    await expect(page.locator(".hud-exit")).toBeVisible();
    await expect(page.locator(".hud-exit")).toHaveAttribute("href", "../../");
    await closeMenu(page);
  });
});

test.describe("drive app menu mobile", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("shows a usable body and caps long menus", async ({ page }) => {
    await page.goto(
      "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=menu-mobile-layout",
    );
    await waitForDrive(page);
    await openMenu(page);

    const compact = await page.evaluate(() => {
      const dialog = document.querySelector<HTMLElement>("#app-menu");
      const header = document.querySelector<HTMLElement>("#app-menu .app-menu-header");
      const body = document.querySelector<HTMLElement>("#app-menu .app-menu-body");
      if (!dialog || !header || !body) {
        return null;
      }
      const rect = dialog.getBoundingClientRect();
      const headerRect = header.getBoundingClientRect();
      const bodyRect = body.getBoundingClientRect();
      const first = body.firstElementChild as HTMLElement | null;
      const firstRect = first?.getBoundingClientRect();
      const bodyStyle = getComputedStyle(body);
      return {
        height: rect.height,
        top: rect.top,
        bottom: rect.bottom,
        headerBottom: headerRect.bottom,
        bodyTop: bodyRect.top,
        bodyBottom: bodyRect.bottom,
        bodyHeight: bodyRect.height,
        firstTop: firstRect?.top ?? 0,
        firstBottom: firstRect?.bottom ?? 0,
        overflowY: bodyStyle.overflowY,
        scrollHeight: body.scrollHeight,
        clientHeight: body.clientHeight,
        cap: Math.min(window.innerHeight * 0.8, 640),
        viewportHeight: window.innerHeight,
      };
    });

    expect(compact).not.toBeNull();
    if (!compact) {
      return;
    }
    expect(compact.bodyHeight).toBeGreaterThanOrEqual(88);
    expect(compact.headerBottom).toBeLessThanOrEqual(compact.bodyTop + 1);
    expect(compact.firstTop).toBeGreaterThanOrEqual(compact.bodyTop - 1);
    expect(compact.firstBottom).toBeLessThanOrEqual(compact.bodyBottom + 1);
    expect(compact.overflowY).toBe("auto");
    // The short drive menu fits its content without stretching to the cap.
    expect(compact.scrollHeight).toBeLessThanOrEqual(compact.clientHeight + 1);
    expect(compact.height).toBeLessThan(compact.cap);
    expect(compact.top).toBeGreaterThanOrEqual(-1);
    expect(compact.bottom).toBeLessThanOrEqual(compact.viewportHeight + 1);

    const long = await page.evaluate(() => {
      const dialog = document.querySelector<HTMLElement>("#app-menu");
      const body = document.querySelector<HTMLElement>("#app-menu .app-menu-body");
      if (!dialog || !body) {
        return null;
      }
      for (let index = 0; index < 30; index += 1) {
        const item = document.createElement("button");
        item.type = "button";
        item.textContent = `Extra item ${index}`;
        body.append(item);
      }
      const rect = dialog.getBoundingClientRect();
      const bodyRect = body.getBoundingClientRect();
      const bodyStyle = getComputedStyle(body);
      body.scrollTop = body.scrollHeight;
      return {
        height: rect.height,
        top: rect.top,
        bottom: rect.bottom,
        bodyHeight: bodyRect.height,
        scrollHeight: body.scrollHeight,
        clientHeight: body.clientHeight,
        scrollTop: body.scrollTop,
        overflowY: bodyStyle.overflowY,
        cap: Math.min(window.innerHeight * 0.8, 640),
        viewportHeight: window.innerHeight,
      };
    });

    expect(long).not.toBeNull();
    if (!long) {
      return;
    }
    expect(long.height).toBeLessThanOrEqual(long.cap + 1);
    expect(long.bodyHeight).toBeGreaterThanOrEqual(88);
    expect(long.overflowY).toBe("auto");
    expect(long.scrollHeight).toBeGreaterThan(long.clientHeight);
    expect(long.scrollTop).toBeGreaterThan(0);
    expect(long.top).toBeGreaterThanOrEqual(-1);
    expect(long.bottom).toBeLessThanOrEqual(long.viewportHeight + 1);
  });
});

test.describe("viewer app menus", () => {
  test.use({ viewport: { width: 1280, height: 720 } });

  test("garage exposes exit outside the menu and reset camera inside", async ({ page }) => {
    await page.goto("/web/garage/?track=../../fixtures/tracks/minimal/pack.sima&v=cp6");
    await waitForGarage(page);

    const exit = page.locator("#viewer-controls > .hud-exit");
    await expect(exit).toBeVisible();
    await expect(exit).toHaveAttribute("href", "../../");
    await expect(exit).toHaveAttribute("aria-label", "Exit garage");

    await openMenu(page);
    await expect(page.locator("#app-menu")).toBeVisible();
    await expect(page.locator("#reset-camera")).toBeVisible();
    await expect(page.locator("#app-menu .hud-exit")).toHaveCount(0);
    await closeMenu(page);

    await clickMenuControl(page, "#reset-camera");
    await expect(page.locator("#app-menu")).toBeHidden();
  });

  test("track viewer exposes reset camera and exit through the menu", async ({ page }) => {
    await page.goto("/web/track-viewer/?track=../../fixtures/tracks/minimal/pack.sima&v=cp6");
    await waitForTrack(page);

    await openMenu(page);
    await expect(page.locator("#app-menu")).toBeVisible();
    await expect(page.locator("#reset-camera")).toBeVisible();
    await expect(page.locator(".hud-exit")).toBeVisible();
    await expect(page.locator(".hud-exit")).toHaveAttribute("href", "../../");
    await closeMenu(page);

    await clickMenuControl(page, "#reset-camera");
    await expect(page.locator("#app-menu")).toBeHidden();
  });
});

test.describe("race panel desktop", () => {
  test.use({ viewport: { width: 1280, height: 720 } });

  test("sits near the top of the drive view", async ({ page }) => {
    await page.goto("/web/drive/?track=race-loop&ai=3&v=menu-race-desktop");
    await waitForDrive(page);
    await expect(page.locator("#race-panel")).toBeVisible();

    const panel = await page.locator("#race-panel").boundingBox();
    expect(panel).not.toBeNull();
    if (!panel) {
      return;
    }
    expect(panel.y).toBeGreaterThanOrEqual(0);
    expect(panel.y).toBeLessThanOrEqual(24);
  });
});

test.describe("race panel mobile portrait", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("wraps into two rows and clears the hamburger", async ({ page }) => {
    await page.goto("/web/drive/?track=race-loop&ai=3&v=menu-race-mobile");
    await waitForDrive(page);
    await expect(page.locator("#race-panel")).toBeVisible();
    await expect(page.getByTestId("race-ai")).toBeVisible();

    const layout = await page.evaluate(() => {
      const panel = document.querySelector<HTMLElement>("#race-panel");
      const menu = document.querySelector<HTMLElement>("#menu-open");
      if (!panel || !menu) {
        return null;
      }
      const style = getComputedStyle(panel);
      const stats = Array.from(panel.querySelectorAll<HTMLElement>(".race-stat"))
        .filter((element) => !element.hidden && getComputedStyle(element).display !== "none")
        .map((element) => {
          const rect = element.getBoundingClientRect();
          return {
            label: element.querySelector(".race-label")?.textContent?.trim() ?? "",
            top: Math.round(rect.top),
            left: rect.left,
            right: rect.right,
          };
        });
      const panelRect = panel.getBoundingClientRect();
      const menuRect = menu.getBoundingClientRect();
      return {
        display: style.display,
        columns: style.gridTemplateColumns.split(" ").filter(Boolean).length,
        stats,
        panel: {
          top: panelRect.top,
          left: panelRect.left,
          right: panelRect.right,
          bottom: panelRect.bottom,
        },
        menu: {
          top: menuRect.top,
          left: menuRect.left,
          right: menuRect.right,
          bottom: menuRect.bottom,
        },
      };
    });

    expect(layout).not.toBeNull();
    if (!layout) {
      return;
    }

    expect(layout.display).toBe("grid");
    expect(layout.columns).toBe(4);
    expect(layout.stats.map((stat) => stat.label)).toEqual([
      "Position",
      "Lap",
      "Sector",
      "Current",
      "Last",
      "Best",
      "AI",
    ]);

    const rowTops = Array.from(new Set(layout.stats.map((stat) => stat.top)));
    expect(rowTops).toHaveLength(2);
    const firstRow = layout.stats.filter((stat) => stat.top === rowTops[0]);
    const secondRow = layout.stats.filter((stat) => stat.top === rowTops[1]);
    expect(firstRow).toHaveLength(4);
    expect(secondRow).toHaveLength(layout.stats.length - 4);
    expect(rowTops[0]).toBeLessThan(rowTops[1]);

    expect(layout.panel.top).toBeGreaterThanOrEqual(0);
    expect(layout.panel.top).toBeLessThanOrEqual(24);
    expect(layout.panel.right).toBeLessThanOrEqual(layout.menu.left + 1);
  });
});
