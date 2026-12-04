// @ts-nocheck
// T3a/T3b spike: wgpu WebGL2 -> XRWebGLLayer, no WebGPU flags, no XRGPUBinding.
// Standalone probe; no sim-render or production imports.
// T3b default mode renders the real Mazda RX-7 + loop-spline track packs through
// the same external-framebuffer seam. `?selftest=1` keeps the cube/grid probe.
// See docs/spikes/vr-t3b.md and docs/spikes/vr-wgpu-webgl2-xr.md.

import initWasm, {
  probe_init,
  probe_adapter_info,
  probe_load_scene,
  probe_scene_info,
  render_external,
  render_scene,
} from "../pkg/wgpu-gl-xr-probe/wgpu_gl_xr_probe.js";

const canvas = document.querySelector("#gl");
const preview = document.querySelector("#preview");
const panel = document.querySelector("#panel");
const stats = document.querySelector("#stats");
const errorBox = document.querySelector("#error");
const enterButton = document.querySelector("#enter");
const exitButton = document.querySelector("#exit");
const testButton = document.querySelector("#test");
const sceneTestButton = document.querySelector("#scenetest");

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

const params = new URLSearchParams(location.search);
const RAW_CLEAR = params.get("rawclear") === "1";
const NO_DEPTH = params.get("nodepth") === "1";
// `?selftest=1` is the cube/grid probe; everything else is the real scene.
const SCENE_MODE = params.get("selftest") !== "1";

const state = {
  gl: null,
  adapter: "",
  supportLines: [],
  scene: { loaded: false, loading: false, info: null, loadMs: 0 },
  xr: {
    session: null,
    layer: null,
    refSpace: null,
    frameDeltas: [],
    cpuMs: [],
    frames: 0,
    lastTime: 0,
    lastRender: "",
    drawCalls: 0,
    triangles: 0,
  },
};

function log(message) {
  logLines.push(message);
  if (logLines.length > 24) logLines.shift();
  renderPanel();
}

function renderPanel() {
  if (!panel) return;
  const lines = [...state.supportLines];
  if (logLines.length) lines.push("", ...logLines);
  panel.textContent = lines.join("\n");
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
  console.error("[wgpu-gl-xr-probe]", error);
}

function clearError() {
  if (errorBox) errorBox.textContent = "";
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

function bandOccupancy(gl, x, y, width, height, threshold = 30) {
  const pixels = new Uint8Array(width * height * 4);
  gl.readPixels(x, y, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  let lit = 0;
  for (let index = 0; index < pixels.length; index += 4) {
    if (pixels[index] + pixels[index + 1] + pixels[index + 2] > threshold) lit += 1;
  }
  return lit / (width * height);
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
// Pages fixture copy (`../../fixtures/...`) so the dev preview works even
// before build-pages.sh copies the probe's assets directory. All URLs are
// relative to the page.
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

async function loadRealScene() {
  if (state.scene.loaded || state.scene.loading) return;
  state.scene.loading = true;
  clearError();
  const car = await fetchFirstPack([
    "./assets/mazda-rx7.sima",
    "../../fixtures/cars/mazda-rx7/mazda-rx7.sima",
  ]);
  log(
    `scene: car pack ${(car.bytes.byteLength / (1024 * 1024)).toFixed(
      1,
    )} MiB from ${car.url}`,
  );
  const track = await fetchFirstPack([
    "./assets/loop-spline-point-terrain.sima",
    "../../fixtures/tracks/loop-spline-point-terrain/pack.sima",
  ]);
  log(
    `scene: track pack ${(track.bytes.byteLength / (1024 * 1024)).toFixed(
      1,
    )} MiB from ${track.url}`,
  );
  const started = performance.now();
  const infoJson = probe_load_scene(car.bytes, track.bytes);
  state.scene.loadMs = performance.now() - started;
  state.scene.info = JSON.parse(infoJson);
  state.scene.loaded = true;
  state.scene.loading = false;
  log(`scene: built real geometry in ${fmt(state.scene.loadMs, 0)} ms`);
  log(`scene: ${infoJson}`);
  updateStats();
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
    lines.push(`adapter: ${state.adapter}`);
  }

  state.supportLines = lines;
  renderPanel();
  return { hasXR, immersive };
}

async function runSelfTest() {
  const gl = state.gl;
  if (!gl) throw new Error("webgl2 unavailable");
  const width = 1024;
  const height = 512;
  const target = makeTarget(gl, width, height);
  trackedFramebuffer = target.framebuffer;

  const halfWidth = width / 2;
  const viewports = new Float32Array([
    0, 0, halfWidth, height, halfWidth, 0, halfWidth, height,
  ]);
  const projection = perspective(60, halfWidth / height, 0.05, 100);
  const view = lookAt([0, 1.6, 0], [0, 1.15, -1.6], [0, 1, 0]);
  const projections = new Float32Array([...projection, ...projection]);
  const views = new Float32Array([...view, ...view]);
  const tints = new Float32Array([1, 0.1, 0.1, 1, 0.1, 0.1, 1, 1]);

  const blitsBefore = counters.blits;
  const bindsBefore = counters.bindsToTarget;
  const started = performance.now();
  const info = render_external(
    target.framebuffer,
    width,
    height,
    2,
    viewports,
    projections,
    views,
    tints,
    !NO_DEPTH,
  );
  const cpuMs = performance.now() - started;
  const blits = counters.blits - blitsBefore;
  const directBinds = counters.bindsToTarget - bindsBefore;

  gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer);
  const left = readPixel(gl, Math.floor(width / 4), Math.floor(height / 2));
  const right = readPixel(gl, Math.floor((3 * width) / 4), Math.floor(height / 2));
  const bandHeight = Math.floor(height / 8);
  const rowProfile = [];
  for (let band = 0; band < 8; band += 1) {
    rowProfile.push(bandOccupancy(gl, 0, band * bandHeight, width, bandHeight));
  }
  const quarter = Math.floor(height / 4);
  const bottomOccupancy = bandOccupancy(gl, 0, 0, width, quarter);
  const topOccupancy = bandOccupancy(gl, 0, height - quarter, width, quarter);
  const status = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
  const glError = gl.getError();
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);

  const leftTinted = left[0] > left[2] + 8;
  const rightTinted = right[2] > right[0] + 8;
  const complete = status === gl.FRAMEBUFFER_COMPLETE;

  // Exercise the cached-wrapper path: a second render on the same FBO/size
  // must not recreate the wgpu texture or the HAL external-framebuffer wrapper.
  const second = render_external(
    target.framebuffer,
    width,
    height,
    2,
    viewports,
    projections,
    views,
    tints,
    !NO_DEPTH,
  );

  const result = {
    mode: "cube",
    info,
    second,
    width,
    height,
    cpuMs,
    blits,
    directBinds,
    left,
    right,
    leftTinted,
    rightTinted,
    bottomOccupancy,
    topOccupancy,
    rowProfile,
    upright: bottomOccupancy > topOccupancy,
    complete,
    glError,
    depthFormat: "depth24plus",
    passed:
      complete &&
      glError === 0 &&
      blits === 0 &&
      directBinds > 0 &&
      leftTinted &&
      rightTinted &&
      bottomOccupancy > topOccupancy,
  };

  log(`FBO self-test: ${result.passed ? "PASS" : "FAIL"}`);
  log(
    `  no-copy: blits=${blits} directFboBinds=${directBinds} status=${
      complete ? "COMPLETE" : `0x${status.toString(16)}`
    } glError=${glError}`,
  );
  log(
    `  left=${left.join(",")} tinted=${leftTinted}; right=${right.join(
      ",",
    )} tinted=${rightTinted}`,
  );
  log(
    `  orientation: bottom=${fmt(bottomOccupancy, 3)} top=${fmt(
      topOccupancy,
      3,
    )} upright=${bottomOccupancy > topOccupancy}`,
  );
  log(`  row profile (y=0..h): ${rowProfile.map((v) => fmt(v, 3)).join(" ")}`);
  log(`  ${info}`);
  log(`  reuse: ${second}`);
  log(`  cpu_ms=${fmt(cpuMs, 3)}`);

  if (!glError) {
    gl.deleteFramebuffer(target.framebuffer);
    gl.deleteTexture(target.texture);
  }
  trackedFramebuffer = null;
  return result;
}

async function runSceneTest() {
  const gl = state.gl;
  if (!gl) throw new Error("webgl2 unavailable");
  if (!state.scene.loaded) throw new Error("real scene not loaded");
  const info = state.scene.info || {};

  const width = 1024;
  const height = 512;
  const half = width / 2;
  const target = makeTarget(gl, width, height);
  trackedFramebuffer = target.framebuffer;

  const eyeHeight = Array.isArray(info.eye) ? info.eye[1] : 1.4;
  const targetPoint = Array.isArray(info.target) ? info.target : [0, 1.0, -6];
  const ipd = 0.032;
  const viewports = new Float32Array([
    0, 0, half, height, half, 0, half, height,
  ]);
  const projection = perspective(60, half / height, 0.05, 500);
  const leftView = lookAt([-ipd, eyeHeight, 0], targetPoint, [0, 1, 0]);
  const rightView = lookAt([ipd, eyeHeight, 0], targetPoint, [0, 1, 0]);
  const projections = new Float32Array([...projection, ...projection]);
  const views = new Float32Array([...leftView, ...rightView]);

  const blitsBefore = counters.blits;
  const bindsBefore = counters.bindsToTarget;
  const started = performance.now();
  const renderInfo = render_scene(
    target.framebuffer,
    width,
    height,
    2,
    viewports,
    projections,
    views,
    !NO_DEPTH,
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

  const second = render_scene(
    target.framebuffer,
    width,
    height,
    2,
    viewports,
    projections,
    views,
    !NO_DEPTH,
  );

  const complete = status === gl.FRAMEBUFFER_COMPLETE;
  const result = {
    mode: "t3b-real-scene",
    scene: info,
    renderInfo,
    second,
    width,
    height,
    cpuMs,
    blits,
    directBinds,
    ...eyes,
    complete,
    glError,
    depthFormat: "depth24plus",
    drawsPerView: info.drawsPerView,
    trianglesPerFrame: info.triangles * 2,
    nonEmptyBothEyes:
      eyes.leftOccupancy > 0.1 && eyes.rightOccupancy > 0.1,
    viewsDiffer: eyes.diffFraction > 0.01 && eyes.meanAbsDiff > 1.0,
  };
  result.passed =
    complete &&
    glError === 0 &&
    blits === 0 &&
    directBinds > 0 &&
    result.nonEmptyBothEyes &&
    result.viewsDiffer;

  log(`real-scene FBO test: ${result.passed ? "PASS" : "FAIL"}`);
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
  log(
    `  centres: left=${eyes.centerLeft.join(",")} right=${eyes.centerRight.join(
      ",",
    )}`,
  );
  log(`  ${renderInfo}`);
  log(`  reuse: ${second}`);
  log(`  cpu_ms=${fmt(cpuMs, 3)}`);
  log(
    `  geometry: ${info.vertices} verts, ${info.triangles} triangles, ${info.sourceMeshes} source meshes`,
  );

  if (!glError) {
    gl.deleteFramebuffer(target.framebuffer);
    gl.deleteTexture(target.texture);
  }
  trackedFramebuffer = null;
  return result;
}

function updateStats() {
  const xr = state.xr;
  const deltas = summarize(xr.frameDeltas);
  const cpu = summarize(xr.cpuMs);
  const lines = [];
  if (SCENE_MODE) {
    const info = state.scene.info;
    if (info) {
      lines.push(
        `scene: ${info.vertices} verts · ${info.triangles} tris · ${info.sourceMeshes} meshes`,
      );
      lines.push(`load/build: ${fmt(state.scene.loadMs, 0)} ms`);
    } else {
      lines.push("scene: loading…");
    }
  } else {
    lines.push("scene: cube/grid self-test mode");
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
    "format: rgba8unorm; depth: depth24plus (wgpu-owned, attached by the HAL)",
  );
  setStats(lines.join("\n"));
}

async function enterVR() {
  clearError();
  if (!navigator.xr) throw new Error("navigator.xr is absent");
  const supported = await navigator.xr.isSessionSupported("immersive-vr");
  if (!supported) throw new Error("immersive-vr is not supported");
  const gl = state.gl;
  if (!gl) throw new Error("WebGL2 context missing");
  if (SCENE_MODE && !state.scene.loaded) {
    throw new Error("real scene is still loading");
  }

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
        const tints = new Float32Array(views.length * 4);
        for (let index = 0; index < views.length; index += 1) {
          const view = views[index];
          const vp = layer.getViewport(view);
          viewports.set([vp.x, vp.y, vp.width, vp.height], index * 4);
          projections.set(view.projectionMatrix, index * 16);
          viewMatrices.set(view.transform.inverse.matrix, index * 16);
          tints.set([1, 1, 1, 1], index * 4);
        }

        const width = layer.framebufferWidth;
        const height = layer.framebufferHeight;
        gl.bindFramebuffer(gl.FRAMEBUFFER, layer.framebuffer);
        const framebufferStatus = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
        const firstFrame = state.xr.frames === 0;
        if (firstFrame) {
          const framebuffer = layer.framebuffer;
          const framebufferType = framebuffer
            ? (framebuffer.constructor && framebuffer.constructor.name) ||
              typeof framebuffer
            : "missing";
          log(
            `rawclear=${RAW_CLEAR ? 1 : 0} nodepth=${NO_DEPTH ? 1 : 0} layer framebuffer: ${
              framebuffer ? "present" : "absent"
            } type=${String(framebufferType)}`,
          );
          log(
            `layer size: ${width}x${height} FBO status after bind: ${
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
        let cpuMs = 0;
        let renderInfo = "";
        if (RAW_CLEAR) {
          gl.disable(gl.SCISSOR_TEST);
          gl.viewport(0, 0, width, height);
          gl.clearColor(1, 0, 1, 1);
          gl.clear(gl.COLOR_BUFFER_BIT);
          gl.flush();
        } else {
          const started = performance.now();
          if (SCENE_MODE) {
            renderInfo = render_scene(
              layer.framebuffer,
              width,
              height,
              views.length,
              viewports,
              projections,
              viewMatrices,
              !NO_DEPTH,
            );
          } else {
            renderInfo = render_external(
              layer.framebuffer,
              width,
              height,
              views.length,
              viewports,
              projections,
              viewMatrices,
              tints,
              !NO_DEPTH,
            );
          }
          cpuMs = performance.now() - started;
          gl.flush();
        }
        const center = readPixel(
          gl,
          Math.floor(width / 2),
          Math.floor(height / 2),
        );
        if (firstFrame || state.xr.frames % 60 === 0) {
          log(
            `center RGBA${RAW_CLEAR ? " (rawclear)" : ""}: ${center.join(",")}`,
          );
          if (renderInfo) log(renderInfo);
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
    `entered immersive-vr; scene=${
      SCENE_MODE ? "real" : "cube"
    }; views per frame: 2; layer ${layer.framebufferWidth}x${
      layer.framebufferHeight
    }`,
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
  state.adapter = await probe_init(canvas);
  const detection = await detect();

  testButton.disabled = false;
  enterButton.disabled = !detection.hasXR || !detection.immersive;
  if (sceneTestButton) sceneTestButton.disabled = true;

  testButton.addEventListener("click", async () => {
    clearError();
    try {
      await runSelfTest();
    } catch (error) {
      showError(error);
    }
  });
  if (sceneTestButton) {
    sceneTestButton.addEventListener("click", async () => {
      clearError();
      try {
        await runSceneTest();
      } catch (error) {
        showError(error);
      }
    });
  }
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

  if (SCENE_MODE) {
    try {
      await loadRealScene();
      if (sceneTestButton) sceneTestButton.disabled = false;
      log(`probe_scene_info: ${probe_scene_info()}`);
    } catch (error) {
      state.scene.loading = false;
      showError(error);
    }
  }

  if (params.get("selftest") === "1") {
    try {
      const result = await runSelfTest();
      window.__selftestResult = result;
    } catch (error) {
      window.__selftestResult = { passed: false, error: String(error) };
      showError(error);
    }
    window.__selftestDone = true;
  } else if (params.get("scene") === "1") {
    try {
      const result = await runSceneTest();
      window.__sceneResult = result;
    } catch (error) {
      window.__sceneResult = { passed: false, error: String(error) };
      showError(error);
    }
    window.__sceneDone = true;
  }

  updateStats();
}

main().catch((error) => {
  showError(error);
  log(`fatal: ${error && error.message ? error.message : error}`);
});
