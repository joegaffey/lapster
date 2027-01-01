import { expect, test, type Page } from "@playwright/test";
import {
  clickMenuControl,
  clickMenuKeepOpenControl,
  openMenu,
} from "./menu-helpers";

const DRIVE_URL =
  "/web/drive/?track=../../fixtures/tracks/minimal/pack.sima&car=../../fixtures/cars/minimal/pack.sima&v=xr";

interface FakeXrOptions {
  supported?: boolean;
  failRequest?: boolean;
  failAnimationFrame?: boolean;
}

/**
 * Skip visibly when the browser cannot create a WebGL2 context.
 *
 * The viewer builds its scene on WebGL2; hosted CI may not expose it. Calling
 * this at the start of every test keeps the suite honest instead of passing on
 * a viewer that failed to boot for lack of a context.
 */
async function requireWebgl2(page: Page) {
  const available = await page.evaluate(() => {
    try {
      return document.createElement("canvas").getContext("webgl2") !== null;
    } catch {
      return false;
    }
  });
  test.skip(!available, "requires WebGL2");
}

/**
 * Install a deterministic, hardware-free WebXR stand-in before the page boots.
 *
 * The session accepts `local-floor`, wraps a fake `XRWebGLLayer`, and holds the
 * animation-frame callback instead of running the XR loop, so tests observe
 * the presentation lifecycle without a headset or real GL framebuffer.
 */
async function installFakeXr(page: Page, options: FakeXrOptions = {}) {
  await page.addInitScript((opts: FakeXrOptions) => {
    const w = window as any;
    const mock = {
      supportChecks: 0,
      requestCount: 0,
      requestedMode: null as string | null,
      requestedFeatures: null as string[] | null,
      ended: false,
      session: null as any,
      layer: null as any,
    };
    w.__xrMock = mock;

    class FakeXrSession {
      listeners: Record<string, Array<(event: any) => void>> = {};
      renderState: any = null;
      rafCallback: any = null;
      ended = false;

      addEventListener(type: string, handler: (event: any) => void) {
        (this.listeners[type] ??= []).push(handler);
      }

      removeEventListener(type: string, handler: (event: any) => void) {
        this.listeners[type] = (this.listeners[type] ?? []).filter(
          (candidate) => candidate !== handler,
        );
      }

      updateRenderState(state: any) {
        this.renderState = state;
      }

      async requestReferenceSpace(type: string) {
        return {
          type,
          getOffsetReferenceSpace() {
            return this;
          },
        };
      }

      requestAnimationFrame(callback: any) {
        if (opts.failAnimationFrame) {
          throw new Error("mock XR frame scheduling failed");
        }
        this.rafCallback = callback;
        return 1;
      }

      cancelAnimationFrame() {
        this.rafCallback = null;
      }

      async end() {
        if (this.ended) {
          return;
        }
        this.ended = true;
        mock.ended = true;
        const handlers = (this.listeners.end ?? []).splice(0);
        for (const handler of handlers) {
          handler({ type: "end", session: this });
        }
      }
    }

    class FakeXrWebGlLayer {
      session: any;
      gl: any;
      framebuffer = {};
      framebufferWidth = 1024;
      framebufferHeight = 768;
      fixedFoveation = 0;

      constructor(session: any, gl: any) {
        this.session = session;
        this.gl = gl;
        mock.layer = this;
      }

      getViewport() {
        return { x: 0, y: 0, width: 1024, height: 768 };
      }
    }

    w.XRWebGLLayer = FakeXrWebGlLayer;
    // Headless Chromium exposes makeXRCompatible but rejects it without an XR
    // device, so resolve it on the stand-in context prototypes.
    for (const ctor of [
      (w as any).WebGLRenderingContext,
      (w as any).WebGL2RenderingContext,
    ]) {
      if (ctor?.prototype) {
        Object.defineProperty(ctor.prototype, "makeXRCompatible", {
          configurable: true,
          value: async function makeXRCompatible() {
            return undefined;
          },
        });
      }
    }
    Object.defineProperty(navigator, "xr", {
      configurable: true,
      value: {
        async isSessionSupported(mode: string) {
          mock.supportChecks += 1;
          return opts.supported !== false && mode === "immersive-vr";
        },
        async requestSession(mode: string, init?: { requiredFeatures?: string[] }) {
          mock.requestCount += 1;
          mock.requestedMode = mode;
          mock.requestedFeatures = init?.requiredFeatures ?? null;
          if (opts.failRequest) {
            throw new Error("mock XR request failed");
          }
          const session = new FakeXrSession();
          mock.session = session;
          return session;
        },
      },
    });
  }, options);
}

async function waitForReady(page: Page) {
  await page.waitForFunction(
    () => (window as any).__driveViewerReady === true || (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
}

async function waitForEnterVr(page: Page, state: "available" | "unavailable") {
  await page.waitForFunction(
    (expected) => {
      const button = document.querySelector<HTMLButtonElement>("#enter-vr");
      if (!button) {
        return false;
      }
      return expected === "available"
        ? !button.hidden && !button.disabled && button.textContent === "Enter VR"
        : button.hidden && button.disabled && button.textContent === "VR unavailable";
    },
    state,
    { timeout: 30_000 },
  );
}

async function xrState(page: Page) {
  return page.evaluate(() => {
    const viewer = (window as any).__driveViewer;
    const canvas = document.querySelector<HTMLCanvasElement>("#view");
    const button = document.querySelector<HTMLButtonElement>("#enter-vr");
    return {
      error: (window as any).__driveViewerError,
      hasExternal: viewer.has_external_renderer(),
      // The XR surface is cfg-gated behind `xr-external`; a build without the
      // feature omits these methods, so their presence proves the feature.
      hasRenderXr: typeof viewer.render_xr === "function",
      hasExternalMode: typeof viewer.external_mode === "function",
      presentation: viewer.presentation(),
      racingLine: viewer.racing_line_visible(),
      cameraMode: JSON.parse(viewer.telemetry()).cameraMode,
      canvasVisibility: canvas?.style.visibility ?? "",
      status: document.querySelector("#status")?.textContent ?? "",
      enterVr: {
        hidden: button?.hidden ?? null,
        disabled: button?.disabled ?? null,
        text: button?.textContent ?? null,
      },
    };
  });
}

test("Drive XR smoke: flat boot exposes Enter VR", async ({ page }) => {
  await requireWebgl2(page);
  await installFakeXr(page);
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "available");

  // The fast CI smoke asserts only the flat boot contract: the viewer is ready,
  // the external renderer was never built, and XR is offered from the flat
  // presentation. It must not click Enter VR or call prepare_xr.
  const state = await xrState(page);
  expect(state.error).toBeUndefined();
  expect(state.hasExternal).toBe(false);
  expect(state.presentation).toBe("flat");
  expect(state.status).toBe("ready");
  expect(state.enterVr).toEqual({
    hidden: false,
    disabled: false,
    text: "Enter VR",
  });
});

test("Drive XR boots flat, attaches on first Enter VR, and reuses the renderer", async ({
  page,
}) => {
  await requireWebgl2(page);
  await installFakeXr(page);
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "available");

  // Boot creates the flat viewer only; the external renderer is absent but
  // Enter VR is still offered because navigator.xr and a usable GL context
  // are present.
  const initial = await xrState(page);
  expect(initial.error).toBeUndefined();
  expect(initial.hasExternal).toBe(false);
  expect(initial.hasRenderXr).toBe(true);
  expect(initial.hasExternalMode).toBe(true);
  expect(initial.presentation).toBe("flat");
  expect(initial.racingLine).toBe(true);
  expect(initial.cameraMode).toBe("chase");
  expect(initial.canvasVisibility).toBe("");
  expect(await page.locator("#viewer-loading").isHidden()).toBe(true);

  // Count lazy builds on the static factory so re-entry can prove the external
  // renderer is reused. Read the class from the prototype: the page facade is a
  // Proxy that binds function properties, so `constructor` there is a bound copy.
  await page.evaluate(() => {
    const DriveViewer = Object.getPrototypeOf((window as any).__driveViewer)
      .constructor;
    const original = DriveViewer.prepare_xr.bind(DriveViewer);
    (window as any).__prepareXrCalls = 0;
    DriveViewer.prepare_xr = async (...args: unknown[]) => {
      (window as any).__prepareXrCalls += 1;
      return original(...args);
    };
  });

  await openMenu(page);
  await expect(page.locator("#enter-vr")).toBeVisible();
  await expect(page.locator("#enter-vr")).toBeEnabled();
  await page.locator("#menu-close").click();

  // Pick a non-default camera so the exit path proves it restores the prior
  // presentation instead of merely resetting to chase.
  await clickMenuKeepOpenControl(page, "#camera-mode");
  await expect(page.locator("#camera-mode")).toHaveText("Camera: Bonnet");
  expect((await xrState(page)).cameraMode).toBe("bonnet");

  await clickMenuControl(page, "#enter-vr");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewer?.presentation() === "external" &&
      document.querySelector("#status")?.textContent === "VR",
    undefined,
    { timeout: 60_000 },
  );

  const active = await xrState(page);
  expect(active.error).toBeUndefined();
  expect(active.hasExternal).toBe(true);
  expect(active.presentation).toBe("external");
  expect(active.cameraMode).toBe("cockpit");
  expect(active.racingLine).toBe(true);
  expect(active.canvasVisibility).toBe("hidden");
  expect(active.status).toBe("VR");
  expect(active.enterVr.disabled).toBe(true);
  expect(await page.locator("#viewer-loading").isHidden()).toBe(true);
  expect(await page.evaluate(() => (window as any).__prepareXrCalls)).toBe(1);
  expect(await page.evaluate(() => (window as any).__xrMock.ended)).toBe(false);
  expect(
    await page.evaluate(() => ({
      mode: (window as any).__xrMock.requestedMode,
      features: (window as any).__xrMock.requestedFeatures,
    })),
  ).toEqual({ mode: "immersive-vr", features: ["local-floor"] });

  await page.evaluate(async () => {
    await (window as any).__xrMock.session.end();
  });
  await page.waitForFunction(
    () => {
      const viewer = (window as any).__driveViewer;
      return viewer?.presentation() === "flat";
    },
    undefined,
    { timeout: 60_000 },
  );

  const restored = await xrState(page);
  expect(restored.error).toBeUndefined();
  expect(restored.hasExternal).toBe(true);
  expect(restored.presentation).toBe("flat");
  expect(restored.cameraMode).toBe("bonnet");
  expect(restored.racingLine).toBe(true);
  expect(restored.canvasVisibility).toBe("");
  expect(restored.status).toBe("ready");
  expect(restored.enterVr.disabled).toBe(false);

  // Re-entering reuses the attached external renderer instead of rebuilding it.
  await clickMenuControl(page, "#enter-vr");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewer?.presentation() === "external" &&
      document.querySelector("#status")?.textContent === "VR",
    undefined,
    { timeout: 60_000 },
  );
  expect((await xrState(page)).hasExternal).toBe(true);
  expect(await page.evaluate(() => (window as any).__prepareXrCalls)).toBe(1);

  await page.evaluate(async () => {
    await (window as any).__xrMock.session.end();
  });
  await page.waitForFunction(
    () => (window as any).__driveViewer?.presentation() === "flat",
    undefined,
    { timeout: 60_000 },
  );
});

test("Drive XR failure after entering restores the flat presentation", async ({ page }) => {
  await requireWebgl2(page);
  await installFakeXr(page, { failAnimationFrame: true });
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "available");

  await clickMenuKeepOpenControl(page, "#camera-mode");
  await clickMenuKeepOpenControl(page, "#camera-mode");
  await expect(page.locator("#camera-mode")).toHaveText("Camera: Cockpit");
  await clickMenuKeepOpenControl(page, "#camera-mode");
  await expect(page.locator("#camera-mode")).toHaveText("Camera: Isometric");
  expect((await xrState(page)).cameraMode).toBe("isometric");

  await clickMenuControl(page, "#enter-vr");
  await page.waitForFunction(
    () =>
      document.querySelector("#status")?.textContent ===
      "VR: mock XR frame scheduling failed",
    undefined,
    { timeout: 60_000 },
  );

  const failed = await xrState(page);
  expect(failed.hasExternal).toBe(true);
  expect(failed.hasRenderXr).toBe(true);
  expect(failed.hasExternalMode).toBe(true);
  expect(failed.presentation).toBe("flat");
  expect(failed.cameraMode).toBe("isometric");
  expect(failed.racingLine).toBe(true);
  expect(failed.canvasVisibility).toBe("");
  expect(failed.enterVr.hidden).toBe(false);
  expect(failed.enterVr.disabled).toBe(false);
});

test("Drive XR request failure leaves the flat presentation and re-enables Enter VR", async ({
  page,
}) => {
  await requireWebgl2(page);
  await installFakeXr(page, { failRequest: true });
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "available");

  await clickMenuControl(page, "#enter-vr");
  await page.waitForFunction(
    () =>
      document.querySelector("#status")?.textContent === "VR: mock XR request failed",
    undefined,
    { timeout: 60_000 },
  );

  const failed = await xrState(page);
  // The request fails before the external renderer is built.
  expect(failed.hasExternal).toBe(false);
  expect(failed.hasRenderXr).toBe(true);
  expect(failed.hasExternalMode).toBe(true);
  expect(failed.presentation).toBe("flat");
  expect(failed.cameraMode).toBe("chase");
  expect(failed.canvasVisibility).toBe("");
  expect(failed.status).toBe("VR: mock XR request failed");
  expect(await page.locator("#viewer-loading").isHidden()).toBe(true);
  expect(failed.enterVr.hidden).toBe(false);
  expect(failed.enterVr.disabled).toBe(false);
});

test("Drive XR build failure leaves the flat presentation and re-enables Enter VR", async ({
  page,
}) => {
  await requireWebgl2(page);
  await installFakeXr(page);
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "available");

  // Force the lazy build to fail so the recovery path is exercised.
  await page.evaluate(() => {
    const DriveViewer = Object.getPrototypeOf((window as any).__driveViewer)
      .constructor;
    DriveViewer.prepare_xr = async () => {
      throw new Error("mock XR build failed");
    };
  });

  expect((await xrState(page)).hasExternal).toBe(false);
  await clickMenuControl(page, "#enter-vr");
  await page.waitForFunction(
    () =>
      document.querySelector("#status")?.textContent === "VR: mock XR build failed",
    undefined,
    { timeout: 60_000 },
  );

  const failed = await xrState(page);
  expect(failed.hasExternal).toBe(false);
  expect(failed.presentation).toBe("flat");
  expect(failed.cameraMode).toBe("chase");
  expect(failed.canvasVisibility).toBe("");
  expect(await page.locator("#viewer-loading").isHidden()).toBe(true);
  expect(failed.enterVr.hidden).toBe(false);
  expect(failed.enterVr.disabled).toBe(false);
});

test("Drive XR stays flat and hides Enter VR when navigator.xr is absent", async ({ page }) => {
  await requireWebgl2(page);
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "xr", {
      configurable: true,
      value: undefined,
    });
  });
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "unavailable");

  const state = await xrState(page);
  expect(state.hasExternal).toBe(false);
  expect(state.presentation).toBe("flat");
  expect(state.cameraMode).toBe("chase");
  expect(state.status).toBe("ready");
  expect(state.enterVr).toEqual({
    hidden: true,
    disabled: true,
    text: "VR unavailable",
  });
});

test("Drive XR stays flat and hides Enter VR when immersive-vr is unsupported", async ({
  page,
}) => {
  await requireWebgl2(page);
  await installFakeXr(page, { supported: false });
  await page.goto(DRIVE_URL);
  await page.bringToFront();
  await waitForReady(page);
  await waitForEnterVr(page, "unavailable");

  const state = await xrState(page);
  // Unsupported XR never builds the external renderer.
  expect(state.hasExternal).toBe(false);
  expect(state.hasRenderXr).toBe(true);
  expect(state.hasExternalMode).toBe(true);
  expect(state.presentation).toBe("flat");
  expect(state.cameraMode).toBe("chase");
  expect(state.status).toBe("ready");
  expect(state.enterVr).toEqual({
    hidden: true,
    disabled: true,
    text: "VR unavailable",
  });
  expect(
    await page.evaluate(() => (window as any).__xrMock.supportChecks),
  ).toBeGreaterThan(0);
});
