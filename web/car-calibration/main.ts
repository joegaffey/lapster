import init, { DriveViewer } from "../pkg/sim_render.js";
import { loadPackFromUrl, withPackVersion } from "../src/assets/loader.ts";
import { setupCarCalibration, type CarCalibrationTool } from "../src/ui/car-calibration.ts";
import {
  carsInCategory,
  categoryFromQuery,
  findCar,
  findCarInCategory,
  loadCarPaint,
  loadSelectedCar,
  loadSelectedCategory,
} from "../src/ui/car-selection.ts";
import { cockpitRpmOffset } from "../src/ui/cockpit-offsets.ts";
import { hideLoading, showLoadingFailure } from "../src/ui/loading.ts";
import { rateLimitSteering } from "../src/input/steering-rate.ts";
import { APP_VERSION } from "../src/version.generated.ts";
import { versionedWasmUrl } from "../src/wasm-init.ts";

type CameraMode = "chase" | "bonnet" | "cockpit" | "isometric";

interface CarCalibrationApi {
  open: () => void;
  close: () => void;
  isOpen: () => boolean;
  exportCalibration: () => string;
  collisionDebugEnabled: () => boolean;
  collisionFillEnabled: () => boolean;
}

declare global {
  interface Window {
    __carCalibrationReady?: boolean;
    __carCalibrationError?: string;
    __carCalibrationViewer?: DriveViewer;
    __carCalibration?: CarCalibrationApi;
  }
}

const TRACK_URL = "../../fixtures/tracks/calibration-bay/pack.sima";
const STOP_SPEED_MPS = 0.3;
const STEERING_RATE = 6;

const canvas = document.querySelector<HTMLCanvasElement>("#view")!;
const carNameLabel = document.querySelector<HTMLElement>("#cal-car-name")!;

function resolvedCarSelection() {
  const search = window.location.search;
  const params = new URLSearchParams(search);
  const carParam = params.get("car");
  const catalogCar = findCar(carParam);
  const category = categoryFromQuery(search) ?? catalogCar?.category ?? loadSelectedCategory();
  const categoryCars = carsInCategory(category);
  const car =
    findCarInCategory(carParam, category) ??
    (catalogCar && catalogCar.category === category ? catalogCar : null) ??
    loadSelectedCar(category);
  return { category, categoryCars, car };
}

const selection = resolvedCarSelection();
carNameLabel.textContent = selection.car.name;

const keys = new Set<string>();
let steer = 0;
let gear = 1;
let lastSpeedMps = 0;
let lastFrameMs = performance.now();
let renderScale = 1;

function resizeCanvas(): boolean {
  const ratio = Math.min(window.devicePixelRatio || 1, 2) * renderScale;
  const width = Math.max(1, Math.floor(canvas.clientWidth * ratio));
  const height = Math.max(1, Math.floor(canvas.clientHeight * ratio));
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    return true;
  }
  return false;
}

function isEditableTarget(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      target.tagName === "INPUT" ||
      target.tagName === "SELECT" ||
      target.tagName === "TEXTAREA")
  );
}

async function loadDialTexture(
  file: string,
  apply: (width: number, height: number, rgba: Uint8Array) => void,
): Promise<void> {
  try {
    const url = new URL(`../assets/${file}`, import.meta.url);
    const response = await fetch(url);
    if (!response.ok) {
      throw new Error(`${file} returned ${response.status}`);
    }
    const bitmap = await createImageBitmap(await response.blob());
    const textureCanvas = document.createElement("canvas");
    textureCanvas.width = bitmap.width;
    textureCanvas.height = bitmap.height;
    const context = textureCanvas.getContext("2d");
    if (!context) {
      throw new Error(`could not create ${file} texture context`);
    }
    context.drawImage(bitmap, 0, 0);
    bitmap.close();
    const pixels = context.getImageData(0, 0, textureCanvas.width, textureCanvas.height).data;
    apply(textureCanvas.width, textureCanvas.height, new Uint8Array(pixels.buffer));
  } catch (error) {
    console.warn(`${file} texture unavailable`, error);
  }
}

async function boot() {
  await init(versionedWasmUrl("../pkg/sim_render_bg.wasm"));

  const trackUrl = withPackVersion(TRACK_URL, APP_VERSION);
  const carUrl = withPackVersion(selection.car.url, APP_VERSION);
  const [trackPack, carPack] = await Promise.all([
    loadPackFromUrl(trackUrl),
    loadPackFromUrl(carUrl),
  ]);

  resizeCanvas();
  const paint = loadCarPaint(selection.car.id);
  const paintable = selection.car.paintable === true;
  const viewer = await DriveViewer.create(
    canvas,
    trackPack.bytes,
    [carPack.bytes],
    0,
    undefined,
    0,
    paint,
    [paintable],
  );
  window.__carCalibrationViewer = viewer;

  const info = JSON.parse(viewer.info());
  const packCalibration = JSON.parse(viewer.car_calibration());
  const hasCalibratedDash = Boolean(packCalibration && packCalibration.dash);
  if (!hasCalibratedDash) {
    const rpmOffset = cockpitRpmOffset(info.car.id);
    if (rpmOffset) {
      viewer.set_cockpit_dial_offset("rpm", ...rpmOffset);
    }
  }

  await Promise.all([
    loadDialTexture("speedometer.png", (width, height, rgba) => {
      viewer.set_speedometer_texture(width, height, rgba);
    }),
    loadDialTexture("rpms.png", (width, height, rgba) => {
      viewer.set_rpm_texture(width, height, rgba);
    }),
    loadDialTexture("7seg.png", (width, height, rgba) => {
      viewer.set_gear_texture(width, height, rgba);
    }),
  ]);

  let driveCameraMode: CameraMode = "chase";
  const tool: CarCalibrationTool = setupCarCalibration(viewer, {
    collisionDebugDefault: false,
    getCameraMode: () => driveCameraMode,
    setCameraMode: (mode) => {
      driveCameraMode = mode;
      viewer.set_camera_mode(mode);
    },
  });
  window.__carCalibration = {
    open: () => tool.open(),
    close: () => tool.close(),
    isOpen: () => tool.isOpen(),
    exportCalibration: () => tool.exportCalibration(),
    collisionDebugEnabled: () => tool.collisionDebugEnabled(),
    collisionFillEnabled: () => tool.collisionFillEnabled(),
  };

  const reset = () => {
    keys.clear();
    steer = 0;
    gear = 1;
    lastSpeedMps = 0;
    viewer.reset();
    lastFrameMs = performance.now();
  };

  window.addEventListener("keydown", (event) => {
    if (isEditableTarget(event.target)) {
      return;
    }
    const key = event.key.toLowerCase();
    if (
      key === "w" ||
      key === "a" ||
      key === "s" ||
      key === "d" ||
      key === "r" ||
      key === " " ||
      key === "arrowleft" ||
      key === "arrowright" ||
      key === "arrowup" ||
      key === "arrowdown"
    ) {
      event.preventDefault();
    }
    if (key === "r") {
      if (!event.repeat) {
        reset();
      }
      return;
    }
    keys.add(key);
  });
  window.addEventListener("keyup", (event) => {
    keys.delete(event.key.toLowerCase());
  });
  window.addEventListener("blur", () => keys.clear());

  const onResize = () => {
    if (resizeCanvas()) {
      viewer.resize(canvas.width, canvas.height);
    }
  };
  const observer = new ResizeObserver(onResize);
  observer.observe(canvas);
  window.addEventListener("resize", onResize);

  tool.open();
  window.__carCalibrationReady = true;
  requestAnimationFrame(hideLoading);

  const step = (nowMs: number) => {
    const delta = Math.min(Math.max(nowMs - lastFrameMs, 0), 50) / 1000;
    lastFrameMs = nowMs;

    const forwardKey = keys.has("w") || keys.has("arrowup");
    const reverseKey = keys.has("s") || keys.has("arrowdown");
    const steerLeft = keys.has("a") || keys.has("arrowleft");
    const steerRight = keys.has("d") || keys.has("arrowright");
    const handbrake = keys.has(" ") ? 1 : 0;
    const stopped = Math.abs(lastSpeedMps) < STOP_SPEED_MPS;

    if (stopped && forwardKey && !reverseKey && gear < 0) {
      gear = 1;
    } else if (stopped && reverseKey && !forwardKey && gear > 0) {
      gear = -1;
    }

    let throttle = 0;
    let brake = 0;
    if (forwardKey && reverseKey) {
      brake = 1;
    } else if (forwardKey) {
      if (gear < 0) {
        brake = 1;
      } else {
        throttle = 1;
      }
    } else if (reverseKey) {
      if (gear > 0) {
        brake = 1;
      } else {
        throttle = 1;
      }
    }

    const targetSteer = (steerLeft ? 1 : 0) - (steerRight ? 1 : 0);
    steer = rateLimitSteering(steer, targetSteer, STEERING_RATE, delta);
    const clutch = stopped && throttle < 0.02 ? 1 : 0;

    try {
      viewer.update_with_clutch(
        nowMs / 1000,
        throttle,
        brake,
        steer,
        gear,
        clutch,
        handbrake,
      );
      const telemetry = JSON.parse(viewer.telemetry());
      if (typeof telemetry.speedMps === "number" && Number.isFinite(telemetry.speedMps)) {
        lastSpeedMps = telemetry.speedMps;
      }
    } catch (error) {
      fail(error);
      return;
    }
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

function fail(error: unknown) {
  showLoadingFailure(error);
  const message = error instanceof Error ? error.message : String(error);
  window.__carCalibrationError = message;
  console.error(error);
}

boot().catch(fail);
