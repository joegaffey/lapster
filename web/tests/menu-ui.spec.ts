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
    expect(visibleChildren).toEqual(["fullscreen-open", "menu-open"]);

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

  test("cycles camera views while the app menu stays open", async ({ page }) => {
    await page.goto(
      "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=menu-camera",
    );
    await waitForDrive(page);

    const camera = page.locator("#camera-mode");
    await expect(camera).toHaveText("Camera: Chase");
    await expect(camera).toHaveAttribute("data-menu-keep-open", "");

    await openMenu(page);
    const menu = page.locator("#app-menu");
    await expect(menu).toBeVisible();

    // Count immediate flat renders driven by camera clicks while the menu is
    // open, without changing production behavior.
    const patched = await page.evaluate(() => {
      const viewer = (window as any).__driveViewer;
      const stats = { calls: 0 };
      const target = window as any;
      target.__cameraRenderStats = stats;
      const original = viewer.render_current;
      if (typeof original !== "function") {
        return false;
      }
      viewer.render_current = () => {
        stats.calls += 1;
        return original.apply(viewer, []);
      };
      return viewer.render_current !== original;
    });
    expect(patched).toBe(true);
    const renderCalls = () =>
      page.evaluate(() => (window as any).__cameraRenderStats.calls as number);
    expect(await renderCalls()).toBe(0);

    const expected: Array<[string, string]> = [
      ["Bonnet", "bonnet"],
      ["Cockpit", "cockpit"],
      ["Isometric", "isometric"],
      ["Chase", "chase"],
    ];
    let clicks = 0;
    for (const [label, mode] of expected) {
      await camera.click();
      clicks += 1;
      await expect(camera).toHaveText(`Camera: ${label}`);
      await expect(menu).toBeVisible();
      await expect.poll(renderCalls).toBe(clicks);
      expect(
        await page.evaluate(
          () => JSON.parse((window as any).__driveViewer.telemetry()).cameraMode,
        ),
      ).toBe(mode);
    }

    // Regular menu buttons still close the menu and open their dialogs.
    await clickMenuControl(page, "#setup-open");
    await expect(menu).toBeHidden();
    await expect(page.locator("#car-setup-dialog")).toHaveAttribute("open", "");
    await page.locator("#car-setup-close").click();
    await expect(page.locator("#car-setup-dialog")).toBeHidden();
  });
});

test.describe("drive fullscreen control", () => {
  test.use({ viewport: { width: 1280, height: 720 } });

  test("sits beside the menu and stays synced with fullscreen", async ({ page }) => {
    const pageErrors: string[] = [];
    page.on("pageerror", (error) => pageErrors.push(error.message));
    await page.goto(
      "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=menu-fullscreen",
    );
    await waitForDrive(page);

    const button = page.locator("#fullscreen-open");
    await expect(button).toBeVisible();
    await expect(button).toHaveAttribute("data-menu-static", "");
    await expect(button).toHaveAttribute("aria-label", "Full screen");
    await expect(button).toHaveAttribute("title", "Full screen");
    await expect(button).toHaveAttribute("aria-pressed", "false");
    await expect(button.locator("svg.fullscreen-icon-enter")).toHaveCount(1);
    await expect(button.locator("svg.fullscreen-icon-exit")).toHaveCount(1);

    const placement = await page.evaluate(() => {
      const controls = document.querySelector<HTMLElement>("#viewer-controls");
      const fullscreen = document.querySelector<HTMLElement>("#fullscreen-open");
      const menu = document.querySelector<HTMLElement>("#menu-open");
      if (!controls || !fullscreen || !menu) {
        return null;
      }
      const ids = Array.from(controls.children).map((element) => element.id);
      const fullscreenRect = fullscreen.getBoundingClientRect();
      const menuRect = menu.getBoundingClientRect();
      const enter = fullscreen.querySelector<SVGElement>(".fullscreen-icon-enter");
      const exit = fullscreen.querySelector<SVGElement>(".fullscreen-icon-exit");
      return {
        ids,
        nextIsMenu: fullscreen.nextElementSibling === menu,
        parent: fullscreen.parentElement?.id ?? "",
        insideMenu: Boolean(fullscreen.closest("#app-menu")),
        besideMenu:
          Math.abs(fullscreenRect.top - menuRect.top) <= 2 &&
          Math.abs(fullscreenRect.right + 6 - menuRect.left) <= 3,
        enterDisplay: enter ? getComputedStyle(enter).display : "",
        exitDisplay: exit ? getComputedStyle(exit).display : "",
      };
    });
    expect(placement).not.toBeNull();
    if (!placement) {
      return;
    }
    expect(placement.ids.slice(-2)).toEqual(["fullscreen-open", "menu-open"]);
    expect(placement.nextIsMenu).toBe(true);
    expect(placement.parent).toBe("viewer-controls");
    expect(placement.insideMenu).toBe(false);
    expect(placement.besideMenu).toBe(true);
    expect(placement.enterDisplay).not.toBe("none");
    expect(placement.exitDisplay).toBe("none");

    const iconState = () =>
      page.evaluate(() => {
        const enter = document.querySelector<SVGElement>("#fullscreen-open .fullscreen-icon-enter");
        const exit = document.querySelector<SVGElement>("#fullscreen-open .fullscreen-icon-exit");
        return {
          enter: enter ? getComputedStyle(enter).display : "",
          exit: exit ? getComputedStyle(exit).display : "",
        };
      });

    await page.evaluate(() => {
      let element: Element | null = null;
      Object.defineProperty(document, "fullscreenElement", {
        configurable: true,
        get: () => element,
      });
      Object.defineProperty(document, "fullscreenEnabled", {
        configurable: true,
        get: () => true,
      });
      Object.defineProperty(document.documentElement, "requestFullscreen", {
        configurable: true,
        writable: true,
        value: () => {
          element = document.documentElement;
          document.dispatchEvent(new Event("fullscreenchange"));
          return Promise.resolve();
        },
      });
      Object.defineProperty(document, "exitFullscreen", {
        configurable: true,
        writable: true,
        value: () => {
          element = null;
          document.dispatchEvent(new Event("fullscreenchange"));
          return Promise.resolve();
        },
      });
    });

    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "true");
    await expect(button).toHaveAttribute("aria-label", "Exit full screen");
    await expect(button).toHaveAttribute("title", "Exit full screen");
    expect(await iconState()).toEqual({ enter: "none", exit: "block" });

    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "false");
    await expect(button).toHaveAttribute("aria-label", "Full screen");
    await expect(button).toHaveAttribute("title", "Full screen");
    expect((await iconState()).enter).not.toBe("none");
    expect((await iconState()).exit).toBe("none");

    await page.evaluate(() => {
      Object.defineProperty(document.documentElement, "requestFullscreen", {
        configurable: true,
        writable: true,
        value: () => Promise.reject(new Error("fullscreen blocked")),
      });
    });
    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "false");
    await expect(button).toHaveAttribute("aria-label", "Full screen");
    expect(pageErrors).toEqual([]);
  });

  test("hides in installed PWA modes while the menu stays usable", async ({ context }) => {
    const cases: Array<{
      name: string;
      init: () => void;
    }> = [
      {
        name: "standalone",
        init: () => {
          const original = window.matchMedia.bind(window);
          window.matchMedia = ((query: string) => {
            if (query === "(display-mode: standalone)") {
              return {
                matches: true,
                media: query,
                onchange: null,
                addEventListener() {},
                removeEventListener() {},
                addListener() {},
                removeListener() {},
                dispatchEvent: () => false,
              } as unknown as MediaQueryList;
            }
            return original(query);
          }) as typeof window.matchMedia;
        },
      },
      {
        name: "minimal-ui",
        init: () => {
          const original = window.matchMedia.bind(window);
          window.matchMedia = ((query: string) => {
            if (query === "(display-mode: minimal-ui)") {
              return {
                matches: true,
                media: query,
                onchange: null,
                addEventListener() {},
                removeEventListener() {},
                addListener() {},
                removeListener() {},
                dispatchEvent: () => false,
              } as unknown as MediaQueryList;
            }
            return original(query);
          }) as typeof window.matchMedia;
        },
      },
      {
        name: "window-controls-overlay",
        init: () => {
          const original = window.matchMedia.bind(window);
          window.matchMedia = ((query: string) => {
            if (query === "(display-mode: window-controls-overlay)") {
              return {
                matches: true,
                media: query,
                onchange: null,
                addEventListener() {},
                removeEventListener() {},
                addListener() {},
                removeListener() {},
                dispatchEvent: () => false,
              } as unknown as MediaQueryList;
            }
            return original(query);
          }) as typeof window.matchMedia;
        },
      },
      {
        name: "ios standalone",
        init: () => {
          Object.defineProperty(navigator, "standalone", {
            configurable: true,
            get: () => true,
          });
        },
      },
      {
        name: "android twa referrer",
        init: () => {
          Object.defineProperty(document, "referrer", {
            configurable: true,
            get: () => "android-app://com.example.lapster/",
          });
        },
      },
    ];

    for (const entry of cases) {
      const page = await context.newPage();
      await page.addInitScript(entry.init);
      await page.goto(
        `/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=menu-pwa-${entry.name.replace(/\s+/g, "-")}`,
      );
      await waitForDrive(page);
      await expect(page.locator("#fullscreen-open")).toBeHidden();
      await expect(page.locator("#menu-open")).toBeVisible();
      await openMenu(page);
      await expect(page.locator("#app-menu")).toBeVisible();
      await closeMenu(page);
      await page.close();
    }
  });

  test("hides when the Fullscreen API is unavailable", async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(Element.prototype, "requestFullscreen", {
        configurable: true,
        writable: true,
        value: undefined,
      });
    });
    await page.goto(
      "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=menu-no-fullscreen",
    );
    await waitForDrive(page);
    await expect(page.locator("#fullscreen-open")).toBeHidden();
    await expect(page.locator("#menu-open")).toBeVisible();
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
