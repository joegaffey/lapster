// @ts-nocheck
// T3c spike: render the production Drive scene (real car at the track spawn)
// into an XRWebGLLayer framebuffer through the T3a external-FBO seam. The car
// sits 6 m ahead of the XR local-floor origin. No WebGPU, no XRGPUBinding, no
// flags. Grass is disabled. `?selftest=1` runs the flat offscreen readback
// check for headless verification.
//
// This page complements (and does not replace) the T3b flat-shader probe in
// index.html/main.ts.

import initWasm, { ExternalViewer } from "../pkg/wgpu-gl-xr-probe/wgpu_gl_xr_probe.js";

const canvas = document.querySelector("#gl");
const preview = document.querySelector("#preview");
const panel = document.querySelector("#panel");
const stats = document.querySelector("#stats");
const errorBox = document.querySelector("#error");
const enterButton = document.querySelector("#enter");
const exitButton = document.querySelector("#exit");
const sceneTestButton = document.querySelector("#scenetest");
const cameraButtons = Array.from(
  document.querySelectorAll("button[data-camera]"),
);
const carSelect = document.querySelector("#car");
const modePill = document.querySelector("#mode");

const params = new URLSearchParams(location.search);
const AUTOTEST = params.get("selftest") === "1";

// Bright-car default: the Mango MS7 gp67 pack reads clearly in the XR FBO.
// Mazda stays selectable. Packs are staged next to the page by build.sh, with
// the repo fixtures as the fallback.
const CARS = {
  mango: {
    id: "mango",
    label: "Mango MS7 (bright)",
    packs: [
      "./assets/67gp-mango-ms7.sima",
      "../../fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima",
    ],
  },
  mazda: {
    id: "mazda",
    label: "Mazda RX-7",
    packs: [
      "./assets/mazda-rx7.sima",
      "../../fixtures/cars/mazda-rx7/mazda-rx7.sima",
    ],
  },
};
const CAMERA_MODES = ["chase", "side", "cockpit", "bonnet"];
const DEFAULT_CAR = "mango";
const DEFAULT_CAMERA = "side";

function normalizeCamera(value) {
  const mode = String(value || "").toLowerCase();
  return CAMERA_MODES.includes(mode) ? mode : DEFAULT_CAMERA;
}

function normalizeCar(value) {
  const key = String(value || "").toLowerCase();
  if (key === "mazda" || key === "mazda-rx7") return "mazda";
  if (key === "mango" || key === "67gp-mango-ms7") return "mango";
  return DEFAULT_CAR;
}

const logLines = [];
const counters = { blits: 0, bindsToTarget: 0 };
let trackedFramebuffer = null;

// Count GL framebuffer blits and direct binds of the external target. The T3a
// claim is "no copy": rendering must bind the FBO, never blit into it.
const glProto =
  globalThis.WebGL2RenderingContext && globalThis.WebGL2RenderingContext.prototype;
if (glProto) {
  const originalBlit = glProto.blitFramebuffer;
  glProto.blitFramebuffer = function (...args) {
    counters.blits += 1;
    return originalBlit.apply(this, args);
  };
  const originalBind = glProto.bindFramebuffer;
  glProto.bindFramebuffer = function (target, framebuffer) {
    if (
      target === this.FRAMEBUFFER &&
      trackedFramebuffer &&
      framebuffer === trackedFramebuffer
    ) {
      counters.bindsToTarget += 1;
    }
    return originalBind.call(this, target, framebuffer);
  };
}

const state = {
  gl: null,
  viewer: null,
  scene: {
    loaded: false,
    loading: false,
    info: null,
    loadMs: 0,
    carId: null,
    track: null,
  },
  selection: {
    car: normalizeCar(params.get("car")),
    camera: normalizeCamera(params.get("camera")),
  },
  loadToken: 0,
  xr: {
    session: null,
    layer: null,
    refSpace: null,
    frameDeltas: [],
    cpuMs: [],
    frames: 0,
    lastTime: 0,
    lastRender: "",
  },
};

function log(message) {
  logLines.push(message);
  if (logLines.length > 28) logLines.shift();
  renderPanel();
}

function renderPanel() {
  if (!panel) return;
  panel.textContent = logLines.join("\n");
}

function setStats(text) {
  if (stats) stats.textContent = text;
}

function showError(error) {
  const message =
    error && error.stack
      ? String(error.stack)
      : error && error.message
        ? error.message
        : String(error);
  if (errorBox) errorBox.textContent = message;
  console.error("[wgpu-gl-xr-t3c]", error);
}

function clearError() {
  if (errorBox) errorBox.textContent = "";
}

function selectedCar() {
  return CARS[state.selection.car] || CARS[DEFAULT_CAR];
}

function disposeViewer(viewer) {
  if (!viewer) return;
  try {
    if (typeof viewer.free === "function") viewer.free();
  } catch (error) {
    log(`scene: viewer dispose failed: ${String(error.message || error)}`);
  }
}

function updateControls() {
  for (const button of cameraButtons) {
    const active = button.dataset.camera === state.selection.camera;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", active ? "true" : "false");
  }
  if (carSelect) carSelect.value = state.selection.car;
  if (modePill) {
    modePill.textContent = `camera: ${state.selection.camera} · car: ${
      state.selection.car
    } · toon=off`;
  }
}

function setControlsDisabled(disabled) {
  for (const button of cameraButtons) button.disabled = disabled;
  if (carSelect) carSelect.disabled = disabled;
}

function selectCamera(value) {
  state.selection.camera = normalizeCamera(value);
  if (state.viewer) state.viewer.set_camera_mode(state.selection.camera);
  updateControls();
  updateStats();
  log(`camera: ${state.selection.camera}`);
}

function summarize(values) {
  if (!values.length) return null;
  let min = Infinity;
  let max = -Infinity;
  let sum = 0;
  for (const value of values) {
    min = Math.min(min, value);
    max = Math.max(max, value);
    sum += value;
  }
  return { min, max, avg: sum / values.length, n: values.length };
}

function pushRing(array, value, max = 240) {
  if (!Number.isFinite(value)) return;
  array.push(value);
  if (array.length > max) array.shift();
}

function fmt(value, digits = 2) {
  return Number.isFinite(value) ? value.toFixed(digits) : "—";
}

function webglRenderer() {
  try {
    const probe = document.createElement("canvas").getContext("webgl2");
    if (!probe) return "no webgl2";
    const ext = probe.getExtension("WEBGL_debug_renderer_info");
    const renderer = ext
      ? probe.getParameter(ext.UNMASKED_RENDERER_WEBGL)
      : "renderer hidden";
    return `${probe.getParameter(probe.VERSION)} · ${renderer}`;
  } catch (error) {
    return `webgl2 probe failed: ${error}`;
  }
}

function parseState(text) {
  const result = {};
  for (const part of String(text || "").split(" ")) {
    const split = part.indexOf("=");
    if (split <= 0) continue;
    result[part.slice(0, split)] = part.slice(split + 1);
  }
  return result;
}

function perspective(fovyDegrees, aspect, near, far) {
  const f = 1 / Math.tan((fovyDegrees * Math.PI) / 360);
  const nf = 1 / (near - far);
  const m = new Float32Array(16);
  m[0] = f / aspect;
  m[5] = f;
  m[10] = (far + near) * nf;
  m[11] = -1;
  m[14] = 2 * far * near * nf;
  return m;
}

function sub(a, b) {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}
function dot(a, b) {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}
function cross(a, b) {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}
function normalize(v) {
  const length = Math.hypot(v[0], v[1], v[2]) || 1;
  return [v[0] / length, v[1] / length, v[2] / length];
}

function lookAt(eye, target, up) {
  const z = normalize(sub(eye, target));
  const x = normalize(cross(up, z));
  const y = cross(z, x);
  const m = new Float32Array(16);
  m[0] = x[0];
  m[4] = x[1];
  m[8] = x[2];
  m[12] = -dot(x, eye);
  m[1] = y[0];
  m[5] = y[1];
  m[9] = y[2];
  m[13] = -dot(y, eye);
  m[2] = z[0];
  m[6] = z[1];
  m[10] = z[2];
  m[14] = -dot(z, eye);
  m[15] = 1;
  return m;
}

function makeTarget(gl, width, height) {
  const texture = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, width, height);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  const framebuffer = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
  gl.framebufferTexture2D(
    gl.FRAMEBUFFER,
    gl.COLOR_ATTACHMENT0,
    gl.TEXTURE_2D,
    texture,
    0,
  );
  const status = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  if (status !== gl.FRAMEBUFFER_COMPLETE) {
    throw new Error(`test FBO incomplete: 0x${status.toString(16)}`);
  }
  return { framebuffer, texture };
}

function readPixel(gl, x, y) {
  const value = new Uint8Array(4);
  gl.readPixels(x, y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, value);
  return Array.from(value);
}

// Split a full RGBA8 readback into two eye regions and measure how much is
// non-background and how different the two eyes are.
function analyzeEyes(pixels, width, height, half) {
  const threshold = 45;
  let leftLit = 0;
  let rightLit = 0;
  let diffPixels = 0;
  let diffSum = 0;
  const count = half * height;
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < half; x += 1) {
      const li = (y * width + x) * 4;
      const ri = (y * width + half + x) * 4;
      const ls = pixels[li] + pixels[li + 1] + pixels[li + 2];
      const rs = pixels[ri] + pixels[ri + 1] + pixels[ri + 2];
      if (ls > threshold) leftLit += 1;
      if (rs > threshold) rightLit += 1;
      const d =
        Math.abs(pixels[li] - pixels[ri]) +
        Math.abs(pixels[li + 1] - pixels[ri + 1]) +
        Math.abs(pixels[li + 2] - pixels[ri + 2]);
      diffSum += d;
      if (d > 12) diffPixels += 1;
    }
  }
  const centerLeft = readPixelFrom(pixels, width, Math.floor(half / 2), Math.floor(height / 2));
  const centerRight = readPixelFrom(
    pixels,
    width,
    half + Math.floor(half / 2),
    Math.floor(height / 2),
  );
  return {
    leftOccupancy: leftLit / count,
    rightOccupancy: rightLit / count,
    diffFraction: diffPixels / count,
    meanAbsDiff: diffSum / (count * 3),
    centerLeft,
    centerRight,
  };
}

function readPixelFrom(pixels, width, x, y) {
  const index = (y * width + x) * 4;
  return [
    pixels[index],
    pixels[index + 1],
    pixels[index + 2],
    pixels[index + 3],
  ];
}

function drawPreview(pixels, width, height) {
  if (!preview) return;
  preview.width = width;
  preview.height = height;
  const ctx = preview.getContext("2d");
  if (!ctx) return;
  const image = ctx.createImageData(width, height);
  const rowBytes = width * 4;
  for (let y = 0; y < height; y += 1) {
    // GL readPixels is bottom-left origin; flip for canvas display.
    const src = (height - 1 - y) * rowBytes;
    image.data.set(pixels.subarray(src, src + rowBytes), y * rowBytes);
  }
  ctx.putImageData(image, 0, 0);
}

async function fetchPack(path) {
  const response = await fetch(path, { cache: "no-store" });
  if (!response.ok) {
    throw new Error(`fetch ${path} failed: ${response.status} ${response.statusText}`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

// Fetch the staged pack next to the page (`./assets/...`), falling back to the
// Pages fixture copy (`../../fixtures/...`). All URLs are relative to the page.
async function fetchFirstPack(paths) {
  let lastError = null;
  for (const path of paths) {
    const url = new URL(path, location.href).href;
    log(`scene: fetching ${url}`);
    try {
      const bytes = await fetchPack(url);
      return { bytes, url };
    } catch (error) {
      lastError = error;
      log(`scene: ${String(error.message || error)}`);
    }
  }
  throw lastError || new Error("no pack URLs tried");
}

async function loadTrack() {
  if (state.scene.track) return state.scene.track;
  const track = await fetchFirstPack([
    "./assets/loop-spline-point-terrain.sima",
    "../../fixtures/tracks/loop-spline-point-terrain/pack.sima",
  ]);
  log(
    `scene: track pack ${(track.bytes.byteLength / (1024 * 1024)).toFixed(
      1,
    )} MiB from ${track.url}`,
  );
  state.scene.track = track;
  return track;
}

function endXR() {
  const session = state.xr.session;
  if (!session) return Promise.resolve();
  return new Promise((resolve) => {
    let settled = false;
    const done = () => {
      if (settled) return;
      settled = true;
      resolve();
    };
    try {
      session.addEventListener("end", done);
    } catch {
      /* ignore */
    }
    try {
      const ending = session.end();
      if (ending && typeof ending.catch === "function") ending.catch(done);
    } catch {
      done();
    }
    setTimeout(done, 1500);
  });
}

async function loadSelectedCar() {
  if (state.scene.loading) return;
  const token = ++state.loadToken;
  const car = selectedCar();
  state.scene.loading = true;
  state.scene.loaded = false;
  state.scene.info = null;
  state.scene.carId = null;
  setControlsDisabled(true);
  clearError();
  updateStats();
  try {
    await endXR();
    log(`scene: selected car ${car.label}`);
    const track = await loadTrack();
    const carPack = await fetchFirstPack(car.packs);
    log(
      `scene: car pack ${(carPack.bytes.byteLength / (1024 * 1024)).toFixed(
        1,
      )} MiB from ${carPack.url}`,
    );
    if (token !== state.loadToken) return;

    disposeViewer(state.viewer);
    state.viewer = null;

    const started = performance.now();
    const viewer = await ExternalViewer.create(
      canvas,
      track.bytes,
      carPack.bytes,
      canvas.width,
      canvas.height,
    );
    if (token !== state.loadToken) {
      disposeViewer(viewer);
      return;
    }
    state.viewer = viewer;
    viewer.set_camera_mode(state.selection.camera);
    state.scene.loadMs = performance.now() - started;
    state.scene.info = JSON.parse(viewer.scene_info());
    state.scene.carId = car.id;
    state.scene.loaded = true;

    const info = state.scene.info;
    log(`scene: built production scene in ${fmt(state.scene.loadMs, 0)} ms`);
    log(
      `scene: ${info.stats.vertices} verts · ${info.stats.triangles} tris · ${info.stats.textures} textures · ${info.stats.drawCalls} source draws`,
    );
    log(`state: ${viewer.state()}`);
    log(
      `external: mode=${viewer.external_mode()} grass=${viewer.grass()} grassTexture=${viewer.grass_texture()} outline=${viewer.toon()} camera=${viewer.camera_mode()}`,
    );
  } catch (error) {
    if (token === state.loadToken) showError(error);
    throw error;
  } finally {
    if (token === state.loadToken) {
      state.scene.loading = false;
      setControlsDisabled(false);
      updateControls();
      updateStats();
    }
  }
}

async function detect() {
  const lines = [];
  const hasXR = !!navigator.xr;
  lines.push(`navigator.xr: ${hasXR ? "present" : "absent"}`);
  lines.push(`secure context: ${window.isSecureContext ? "yes" : "NO (HTTPS required)"}`);
  lines.push(`XRWebGLLayer: ${typeof XRWebGLLayer !== "undefined" ? "present" : "absent"}`);
  lines.push(`WebGL2: ${webglRenderer()}`);

  let immersive = false;
  if (hasXR) {
    try {
      immersive = await navigator.xr.isSessionSupported("immersive-vr");
      lines.push(`immersive-vr: ${immersive ? "supported" : "not supported"}`);
    } catch (error) {
      lines.push(`immersive-vr: error ${error.name}: ${error.message}`);
    }
  } else {
    lines.push("immersive-vr: n/a (no WebXR)");
  }

  const gl = state.gl;
  if (gl) {
    const same = canvas.getContext("webgl2") === gl;
    lines.push(`wgpu GL context reused: ${same}`);
    lines.push(
      `makeXRCompatible: ${
        typeof gl.makeXRCompatible === "function" ? "present" : "absent"
      }`,
    );
  }
  lines.push("renderer: production sim-render (not the T3b flat shader)");
  lines.push("grass: off (set_grass_shader_enabled(false))");
  lines.push("no WebGPU, no XRGPUBinding, no browser flags");

  lines.push("", ...logLines);
  logLines.length = 0;
  if (panel) panel.textContent = lines.join("\n");
  return { hasXR, immersive };
}

async function runSelfTest() {
  const gl = state.gl;
  const viewer = state.viewer;
  if (!gl) throw new Error("webgl2 unavailable");
  if (!viewer) throw new Error("production scene not loaded");
  const sceneInfo = state.scene.info || {};
  const carId = state.scene.carId || state.selection.car;
  const selectedCamera = state.selection.camera;
  const viewerCamera = viewer.camera_mode();

  const width = 1024;
  const height = 512;
  const half = width / 2;
  const target = makeTarget(gl, width, height);
  trackedFramebuffer = target.framebuffer;

  const cam = JSON.parse(viewer.flat_camera());
  const eye = cam.eye;
  const look = cam.target;
  const forward = normalize(sub(look, eye));
  const right = normalize(cross(forward, [0, 1, 0]));
  const halfIpd = 0.032;
  const leftEye = [
    eye[0] - right[0] * halfIpd,
    eye[1] - right[1] * halfIpd,
    eye[2] - right[2] * halfIpd,
  ];
  const rightEye = [
    eye[0] + right[0] * halfIpd,
    eye[1] + right[1] * halfIpd,
    eye[2] + right[2] * halfIpd,
  ];
  const leftView = lookAt(leftEye, look, [0, 1, 0]);
  const rightView = lookAt(rightEye, look, [0, 1, 0]);
  const fovDegrees = (cam.fovY * 180) / Math.PI;
  const projection = perspective(fovDegrees, half / height, 0.05, 5000);
  const viewports = new Float32Array([
    0, 0, half, height, half, 0, half, height,
  ]);
  const projections = new Float32Array([...projection, ...projection]);
  const views = new Float32Array([...leftView, ...rightView]);

  const blitsBefore = counters.blits;
  const bindsBefore = counters.bindsToTarget;
  const framesBefore = viewer.frames();
  const started = performance.now();
  const renderInfo = viewer.render(
    target.framebuffer,
    width,
    height,
    viewports,
    projections,
    views,
  );
  const cpuMs = performance.now() - started;
  const blits = counters.blits - blitsBefore;
  const directBinds = counters.bindsToTarget - bindsBefore;

  gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer);
  const pixels = new Uint8Array(width * height * 4);
  gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  const status = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
  const glError = gl.getError();
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);

  const eyes = analyzeEyes(pixels, width, height, half);
  drawPreview(pixels, width, height);

  const second = viewer.render(
    target.framebuffer,
    width,
    height,
    viewports,
    projections,
    views,
  );

  const parsed = parseState(renderInfo);
  const parsedSecond = parseState(second);
  const complete = status === gl.FRAMEBUFFER_COMPLETE;
  const grassOff =
    viewer.grass() === false &&
    viewer.grass_texture() === false &&
    parsed.grass === "off" &&
    parsedSecond.grass === "off";
  const outlineOff =
    viewer.toon() === false &&
    parsed.outline === "off" &&
    parsedSecond.outline === "off";
  const cameraMatches = viewerCamera === selectedCamera;
  const carMatches = carId === state.selection.car;
  const externalMode = viewer.external_mode() === true;
  const productionScene = !!(
    sceneInfo &&
    sceneInfo.stats &&
    sceneInfo.stats.textures > 0 &&
    sceneInfo.stats.vertices > 1000 &&
    sceneInfo.stats.triangles > 1000
  );
  // The production Drive scene carries the real car and track only. The
  // style-spike scene instead has a `vegetation` block and `style-*` meshes.
  const meshNames = Array.isArray(sceneInfo.meshes)
    ? sceneInfo.meshes.map((mesh) => String(mesh.name))
    : [];
  const productionCar = !!(
    sceneInfo.car &&
    sceneInfo.stats &&
    Number(sceneInfo.stats.carTriangles || 0) > 0
  );
  const noStyleVegetation = !sceneInfo.vegetation && !sceneInfo.massFoliage;
  const noStyleTrees = !meshNames.some((name) => name.startsWith("style-"));
  const draws = Number(parsed.draws || 0);
  const triangles = Number(parsed.triangles || 0);
  const nonEmptyBothEyes =
    eyes.leftOccupancy > 0.1 && eyes.rightOccupancy > 0.1;
  const viewsDiffer = eyes.diffFraction > 0.01 && eyes.meanAbsDiff > 1.0;

  const result = {
    mode: "t3c-production-drive-scene",
    car: carId,
    carLabel: selectedCar().label,
    carMatches,
    camera: viewerCamera,
    selectedCamera,
    cameraMatches,
    scene: sceneInfo.stats,
    flatCamera: cam,
    renderInfo,
    second,
    width,
    height,
    cpuMs,
    blits,
    directBinds,
    frames: viewer.frames() - framesBefore,
    ...eyes,
    complete,
    glError,
    depthFormat: "Depth32Float",
    externalMode,
    grassOff,
    outlineOff,
    toon: viewer.toon(),
    grassShader: viewer.grass(),
    grassTexture: viewer.grass_texture(),
    productionScene,
    productionCar,
    noStyleVegetation,
    noStyleTrees,
    draws,
    triangles,
    nonEmptyBothEyes,
    viewsDiffer,
  };
  result.passed =
    complete &&
    glError === 0 &&
    blits === 0 &&
    directBinds > 0 &&
    nonEmptyBothEyes &&
    viewsDiffer &&
    grassOff &&
    outlineOff &&
    cameraMatches &&
    carMatches &&
    externalMode &&
    productionScene &&
    productionCar &&
    noStyleVegetation &&
    noStyleTrees &&
    draws > 0 &&
    triangles > 0;

  log(`full-scene FBO test: ${result.passed ? "PASS" : "FAIL"}`);
  log(
    `  no-copy: blits=${blits} directFboBinds=${directBinds} status=${
      complete ? "COMPLETE" : `0x${status.toString(16)}`
    } glError=${glError}`,
  );
  log(
    `  occupancy: left=${fmt(eyes.leftOccupancy, 3)} right=${fmt(
      eyes.rightOccupancy,
      3,
    )}`,
  );
  log(
    `  stereo difference: meanAbsDiff=${fmt(eyes.meanAbsDiff, 2)} diffFraction=${fmt(
      eyes.diffFraction,
      3,
    )}`,
  );
  log(`  centres: left=${eyes.centerLeft.join(",")} right=${eyes.centerRight.join(",")}`);
  log(`  ${renderInfo}`);
  log(`  reuse: ${second}`);
  log(
    `  grassOff=${grassOff} outlineOff=${outlineOff} camera=${viewerCamera} car=${carId} productionCar=${productionCar} styleTrees=${!noStyleTrees} draws=${draws} triangles=${triangles}`,
  );
  log(`  cpu_ms=${fmt(cpuMs, 3)}`);

  if (!glError) {
    gl.deleteFramebuffer(target.framebuffer);
    gl.deleteTexture(target.texture);
  }
  trackedFramebuffer = null;
  updateStats();
  return result;
}

function updateStats() {
  const xr = state.xr;
  const deltas = summarize(xr.frameDeltas);
  const cpu = summarize(xr.cpuMs);
  const lines = [];
  const info = state.scene.info;
  if (info) {
    lines.push(
      `scene: ${info.stats.vertices} verts · ${info.stats.triangles} tris · ${info.stats.textures} textures`,
    );
    lines.push(`load/build: ${fmt(state.scene.loadMs, 0)} ms`);
  } else {
    lines.push("scene: loading…");
  }
  lines.push(`viewer: ${state.viewer ? "external production renderer" : "not created"}`);
  lines.push(
    `camera: ${state.selection.camera} · car: ${selectedCar().label} (${
      state.selection.car
    })`,
  );
  if (state.viewer) {
    lines.push(
      `grass: ${state.viewer.grass() ? "on" : "off"} · toon/outline: ${
        state.viewer.toon() ? "on" : "off"
      }`,
    );
  }
  lines.push(`frames: ${xr.frames}`);
  if (deltas) {
    lines.push(
      `frame interval ms: avg ${fmt(deltas.avg)} min ${fmt(deltas.min)} max ${fmt(
        deltas.max,
      )}`,
    );
    lines.push(`derived hz: ${fmt(1000 / deltas.avg)}`);
  }
  if (cpu) {
    lines.push(
      `wasm render cpu ms: avg ${fmt(cpu.avg, 3)} min ${fmt(
        cpu.min,
        3,
      )} max ${fmt(cpu.max, 3)}`,
    );
  }
  if (xr.lastRender) lines.push(`last: ${xr.lastRender}`);
  if (xr.layer) {
    lines.push(
      `layer framebuffer: ${xr.layer.framebufferWidth}x${xr.layer.framebufferHeight}`,
    );
    lines.push(`fixedFoveation: ${xr.layer.fixedFoveation ?? "n/a"}`);
  }
  lines.push("MSAA: off (external FBO is sample_count=1; no resolve copy)");
  lines.push(
    "format: rgba8unorm; depth: Depth32Float (wgpu-owned, attached by the HAL)",
  );
  setStats(lines.join("\n"));
}

async function enterVR() {
  clearError();
  if (!navigator.xr) throw new Error("navigator.xr is absent");
  const supported = await navigator.xr.isSessionSupported("immersive-vr");
  if (!supported) throw new Error("immersive-vr is not supported");
  const gl = state.gl;
  const viewer = state.viewer;
  if (!gl) throw new Error("WebGL2 context missing");
  if (!viewer) throw new Error("production scene is still loading");

  const session = await navigator.xr.requestSession("immersive-vr", {
    requiredFeatures: ["local-floor"],
  });
  if (typeof gl.makeXRCompatible === "function") {
    await gl.makeXRCompatible();
  }
  const layer = new XRWebGLLayer(session, gl, {
    alpha: false,
    antialias: false,
    depth: true,
    stencil: false,
  });
  if ("fixedFoveation" in layer) {
    layer.fixedFoveation = 1.0;
  }
  session.updateRenderState({ baseLayer: layer });
  const refSpace = await session.requestReferenceSpace("local-floor");

  state.xr.session = session;
  state.xr.layer = layer;
  state.xr.refSpace = refSpace;
  state.xr.frameDeltas.length = 0;
  state.xr.cpuMs.length = 0;
  state.xr.frames = 0;
  state.xr.lastTime = 0;
  state.xr.lastRender = "";

  session.addEventListener("end", () => {
    state.xr.session = null;
    state.xr.layer = null;
    state.xr.refSpace = null;
    enterButton.disabled = false;
    exitButton.disabled = true;
    log("XR session ended");
    updateStats();
  });

  const onFrame = (time, frame) => {
    if (!state.xr.session) return;
    try {
      const pose = frame.getViewerPose(refSpace);
      if (pose && pose.views.length) {
        const views = pose.views;
        const viewports = new Float32Array(views.length * 4);
        const projections = new Float32Array(views.length * 16);
        const viewMatrices = new Float32Array(views.length * 16);
        for (let index = 0; index < views.length; index += 1) {
          const view = views[index];
          const vp = layer.getViewport(view);
          viewports.set([vp.x, vp.y, vp.width, vp.height], index * 4);
          projections.set(view.projectionMatrix, index * 16);
          viewMatrices.set(view.transform.inverse.matrix, index * 16);
        }

        const width = layer.framebufferWidth;
        const height = layer.framebufferHeight;
        const firstFrame = state.xr.frames === 0;
        gl.bindFramebuffer(gl.FRAMEBUFFER, layer.framebuffer);
        const framebufferStatus = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
        if (firstFrame) {
          const framebufferType = layer.framebuffer
            ? (layer.framebuffer.constructor && layer.framebuffer.constructor.name) ||
              typeof layer.framebuffer
            : "missing";
          log(
            `layer framebuffer: ${
              layer.framebuffer ? "present" : "absent"
            } type=${String(framebufferType)}`,
          );
          log(
            `layer size: ${width}x${height} FBO status: ${
              framebufferStatus === gl.FRAMEBUFFER_COMPLETE
                ? "COMPLETE"
                : `0x${framebufferStatus.toString(16)}`
            }`,
          );
          const colorFormat =
            layer.colorFormat ??
            layer.color_format ??
            "not exposed (assumed RGBA8/rgba8unorm)";
          log(`layer color format: ${String(colorFormat)}`);
        }

        const started = performance.now();
        const renderInfo = viewer.render(
          layer.framebuffer,
          width,
          height,
          viewports,
          projections,
          viewMatrices,
        );
        const cpuMs = performance.now() - started;
        gl.flush();

        if (firstFrame || state.xr.frames % 60 === 0) {
          const center = readPixel(
            gl,
            Math.floor(width / 2),
            Math.floor(height / 2),
          );
          log(`center RGBA: ${center.join(",")}`);
          log(renderInfo);
        }

        if (state.xr.lastTime)
          pushRing(state.xr.frameDeltas, time - state.xr.lastTime);
        state.xr.lastTime = time;
        pushRing(state.xr.cpuMs, cpuMs);
        state.xr.frames += 1;
        state.xr.lastRender = renderInfo;
        if (state.xr.frames % 10 === 0) updateStats();
      }
    } catch (error) {
      showError(error);
    }
    session.requestAnimationFrame(onFrame);
  };

  session.requestAnimationFrame(onFrame);
  enterButton.disabled = true;
  exitButton.disabled = false;
  log(
    `entered immersive-vr; production scene; views per frame: 2; grass off; layer ${layer.framebufferWidth}x${layer.framebufferHeight}`,
  );
  updateStats();
}

async function main() {
  clearError();
  const context = canvas.getContext("webgl2", {
    xrCompatible: true,
    antialias: false,
    alpha: false,
  });
  if (!context) throw new Error("WebGL2 is unavailable on this browser");
  state.gl = context;

  await initWasm();
  const detection = await detect();

  enterButton.disabled = !detection.hasXR || !detection.immersive;
  sceneTestButton.disabled = true;
  updateControls();

  for (const button of cameraButtons) {
    button.addEventListener("click", () =>
      selectCamera(button.dataset.camera),
    );
  }
  if (carSelect) {
    carSelect.addEventListener("change", async () => {
      const next = normalizeCar(carSelect.value);
      if (next === state.selection.car && state.scene.loaded) {
        updateControls();
        return;
      }
      state.selection.car = next;
      updateControls();
      try {
        await loadSelectedCar();
        sceneTestButton.disabled = !state.scene.loaded;
      } catch (error) {
        showError(error);
      }
    });
  }

  sceneTestButton.addEventListener("click", async () => {
    clearError();
    try {
      await runSelfTest();
    } catch (error) {
      showError(error);
    }
  });
  enterButton.addEventListener("click", async () => {
    try {
      await enterVR();
    } catch (error) {
      showError(error);
    }
  });
  exitButton.addEventListener("click", () => {
    const session = state.xr.session;
    if (session) session.end();
  });

  try {
    await loadSelectedCar();
    sceneTestButton.disabled = !state.scene.loaded;
  } catch (error) {
    state.scene.loading = false;
    showError(error);
  }

  if (AUTOTEST) {
    try {
      const result = await runSelfTest();
      window.__driveResult = result;
    } catch (error) {
      window.__driveResult = { passed: false, error: String(error) };
      showError(error);
    }
    window.__driveDone = true;
  }

  updateStats();
}

main().catch((error) => {
  showError(error);
  log(`fatal: ${error && error.message ? error.message : error}`);
});
