// @ts-nocheck
// T2 wgpu -> WebXR probe. Standalone; no sim-render or production imports.
// See docs/spikes/vr-wgpu-probe.md.

import initWasm, {
  probe_init_xr,
  probe_configure,
  probe_adapter_info,
  begin_frame,
  render_view,
  end_frame,
  probe_selftest,
  probe_webgl2_surface,
} from "../pkg/wgpu-xr-probe/wgpu_xr_probe.js";

const enterButton = document.querySelector("#enter");
const exitButton = document.querySelector("#exit");
const probeButton = document.querySelector("#probe");
const panel = document.querySelector("#panel");
const stats = document.querySelector("#stats");
const errorBox = document.querySelector("#error");

const logLines = [];
let xrAdapterRequested = false;
let shimCalls = 0;

// Narrow, spike-only shim for the one primitive wgpu 30.0.1 does not expose:
// RequestAdapterOptions::xr_compatible. It is active only while probe_init_xr()
// is in flight. See the report for the proposed one-field upstream patch.
const gpuCtor = globalThis.GPU;
if (gpuCtor && gpuCtor.prototype && typeof gpuCtor.prototype.requestAdapter === "function") {
  const originalRequestAdapter = gpuCtor.prototype.requestAdapter;
  gpuCtor.prototype.requestAdapter = function (options = {}) {
    if (xrAdapterRequested) {
      shimCalls += 1;
      return originalRequestAdapter.call(this, { ...options, xrCompatible: true });
    }
    return originalRequestAdapter.call(this, options);
  };
}

const state = {
  session: null,
  binding: null,
  layer: null,
  refSpace: null,
  xrDevice: null,
  colorFormat: null,
  depthFormat: "depth24plus",
  lastFrameTime: 0,
  frameDeltas: [],
  cpuMs: [],
  eyeMs: [[], []],
  frames: 0,
  startedAt: 0,
  lastEye: null,
};

function log(message) {
  logLines.push(message);
  if (logLines.length > 24) logLines.shift();
  renderPanel();
}

function setPanel(lines) {
  if (panel) panel.textContent = lines.join("\n");
}

function renderPanel() {
  if (!panel) return;
  const support = state.supportLines || [];
  const lines = [...support];
  if (logLines.length) {
    lines.push("", ...logLines);
  }
  setPanel(lines);
}

function setStats(text) {
  if (stats) stats.textContent = text;
}

function showError(error) {
  const message =
    error && error.stack ? String(error.stack) : error && error.message ? error.message : String(error);
  if (errorBox) errorBox.textContent = message;
  console.error("[wgpu-xr-probe]", error);
}

function clearError() {
  if (errorBox) errorBox.textContent = "";
}

function pushRing(array, value, max = 240) {
  if (!Number.isFinite(value)) return;
  array.push(value);
  if (array.length > max) array.shift();
}

function summarize(array) {
  if (!array.length) return null;
  let min = Infinity;
  let max = -Infinity;
  let sum = 0;
  for (const value of array) {
    min = Math.min(min, value);
    max = Math.max(max, value);
    sum += value;
  }
  return { min, max, avg: sum / array.length, n: array.length };
}

function fmt(value, digits = 2) {
  return Number.isFinite(value) ? value.toFixed(digits) : "—";
}

function webglRenderer() {
  try {
    const canvas = document.createElement("canvas");
    const gl = canvas.getContext("webgl2");
    if (!gl) return "no webgl2";
    const ext = gl.getExtension("WEBGL_debug_renderer_info");
    const renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : "renderer hidden";
    return `${gl.getParameter(gl.VERSION)} · ${renderer}`;
  } catch (error) {
    return `webgl2 probe failed: ${error}`;
  }
}

async function testASeam() {
  const canvas = document.createElement("canvas");
  const gl = canvas.getContext("webgl2", { xrCompatible: true });
  const sameContextBefore = !!gl;
  const makeXRCompatible = !!gl && typeof gl.makeXRCompatible === "function";
  let wgpu = "n/a";
  try {
    wgpu = await probe_webgl2_surface(canvas);
  } catch (error) {
    wgpu = `failed: ${error && error.message ? error.message : error}`;
  }
  const glAgain = canvas.getContext("webgl2");
  return {
    webgl2: sameContextBefore,
    sameContextAfterWgpu: glAgain === gl,
    makeXRCompatible,
    wgpu,
  };
}

async function detect() {
  const lines = [];
  const hasXR = !!navigator.xr;
  const hasGpu = !!navigator.gpu;
  const hasBinding = "XRGPUBinding" in window;
  lines.push(`navigator.xr: ${hasXR ? "present" : "absent"}`);
  lines.push(`secure context: ${window.isSecureContext ? "yes" : "NO (HTTPS required)"}`);
  lines.push(`navigator.gpu: ${hasGpu ? "present" : "absent"}`);
  lines.push(`XRGPUBinding: ${hasBinding ? "present" : "absent (webxr experiments flag?)"}`);
  lines.push(`XRWebGLLayer (Test A baseline): ${typeof XRWebGLLayer !== "undefined" ? "present" : "absent"}`);
  lines.push(`WebGL2: ${webglRenderer()}`);

  let immersiveSupported = false;
  if (hasXR) {
    try {
      immersiveSupported = await navigator.xr.isSessionSupported("immersive-vr");
      lines.push(`immersive-vr: ${immersiveSupported ? "supported" : "not supported"}`);
    } catch (error) {
      lines.push(`immersive-vr: error ${error.name}: ${error.message}`);
    }
  } else {
    lines.push("immersive-vr: n/a");
  }

  if (hasGpu && typeof navigator.gpu.requestAdapter === "function") {
    try {
      const adapter = await navigator.gpu.requestAdapter({ xrCompatible: true });
      lines.push(`requestAdapter({xrCompatible:true}): ${adapter ? "adapter" : "null"}`);
      if (adapter) {
        let info = adapter.info;
        if (!info && typeof adapter.requestAdapterInfo === "function") {
          info = await adapter.requestAdapterInfo();
        }
        if (info) {
          const summary = [info.vendor, info.architecture, info.device, info.description]
            .filter(Boolean)
            .join(" / ");
          if (summary) lines.push(`  adapter: ${summary}`);
        }
      }
    } catch (error) {
      lines.push(`requestAdapter error: ${error.name}: ${error.message}`);
    }
  }

  try {
    const seam = await testASeam();
    lines.push(
      `Test A seam: webgl2=${seam.webgl2} sameContextAfterWgpu=${seam.sameContextAfterWgpu} makeXRCompatible=${seam.makeXRCompatible}`,
    );
    lines.push(`  ${seam.wgpu}`);
    lines.push("  no wgpu API targets XRWebGLLayer.framebuffer (see report)");
  } catch (error) {
    lines.push(`Test A seam diagnostic failed: ${error && error.message ? error.message : error}`);
  }

  if (hasGpu) {
    try {
      const selftest = await probe_selftest();
      lines.push(`wgpu selftest: ${selftest}`);
    } catch (error) {
      const message = error && error.message ? error.message : String(error);
      lines.push(`wgpu selftest failed: ${message}`);
    }
  } else {
    lines.push("wgpu selftest: skipped (no navigator.gpu)");
  }

  state.supportLines = lines;
  renderPanel();
  return { hasXR, hasGpu, hasBinding, immersiveSupported };
}

async function ensureXrDevice() {
  if (state.xrDevice) return state.xrDevice;
  xrAdapterRequested = true;
  try {
    state.xrDevice = await probe_init_xr();
  } finally {
    xrAdapterRequested = false;
  }
  return state.xrDevice;
}

function updateStats() {
  const delta = summarize(state.frameDeltas);
  const cpu = summarize(state.cpuMs);
  const eye0 = summarize(state.eyeMs[0]);
  const eye1 = summarize(state.eyeMs[1]);
  const elapsed = state.startedAt ? (performance.now() - state.startedAt) / 1000 : 0;
  const lines = [];
  lines.push(`adapter: ${probe_adapter_info()}`);
  lines.push(`format: ${state.colorFormat} + ${state.depthFormat}`);
  if (state.lastEye) {
    lines.push(
      `eye texture: ${state.lastEye.width}×${state.lastEye.height} · viewport ${Math.round(
        state.lastEye.viewport.width,
      )}×${Math.round(state.lastEye.viewport.height)} @ (${Math.round(
        state.lastEye.viewport.x,
      )},${Math.round(state.lastEye.viewport.y)})`,
    );
  }
  if (delta) {
    lines.push(
      `frame interval: ${fmt(delta.avg)} ms avg (${fmt(delta.min)}–${fmt(delta.max)}) · ${fmt(
        1000 / delta.avg,
        1,
      )} Hz`,
    );
  }
  if (cpu) {
    lines.push(`CPU encode+submit: ${fmt(cpu.avg)} ms avg (${fmt(cpu.min)}–${fmt(cpu.max)})`);
  }
  if (eye0) lines.push(`eye 0 encode: ${fmt(eye0.avg)} ms avg`);
  if (eye1) lines.push(`eye 1 encode: ${fmt(eye1.avg)} ms avg`);
  lines.push(`frames: ${state.frames} · elapsed ${fmt(elapsed, 1)} s`);
  lines.push("");
  lines.push("CPU/JS timing only; GPU time is not measured (no XR timestamp query).");
  setStats(lines.join("\n"));
}

function onSessionEnded() {
  state.session = null;
  state.binding = null;
  state.layer = null;
  state.refSpace = null;
  state.lastFrameTime = 0;
  state.lastEye = null;
  enterButton.disabled = false;
  exitButton.disabled = true;
  setStats("Session ended. Re-enter VR or re-run the probe.");
}

function onXRFrame(time, frame) {
  const session = state.session;
  if (!session) return;
  session.requestAnimationFrame(onXRFrame);

  try {
    const pose = frame.getViewerPose(state.refSpace);
    if (!pose) return;

    const cpuStart = performance.now();
    begin_frame();

    const eyeThisFrame = [];
    for (let index = 0; index < pose.views.length; index += 1) {
      const view = pose.views[index];
      const sub = state.binding.getViewSubImage(state.layer, view);
      const viewDescriptor = sub.getViewDescriptor ? sub.getViewDescriptor() : {};
      const eyeStart = performance.now();
      render_view(
        sub.colorTexture,
        sub.depthStencilTexture,
        sub.colorTexture.width,
        sub.colorTexture.height,
        sub.colorTexture.depthOrArrayLayers,
        sub.depthStencilTexture.width,
        sub.depthStencilTexture.height,
        sub.depthStencilTexture.depthOrArrayLayers,
        viewDescriptor.baseArrayLayer ?? 0,
        viewDescriptor.arrayLayerCount ?? 1,
        sub.viewport.x,
        sub.viewport.y,
        sub.viewport.width,
        sub.viewport.height,
        new Float32Array(view.projectionMatrix),
        new Float32Array(view.transform.inverse.matrix),
        index,
      );
      eyeThisFrame[index] = performance.now() - eyeStart;
      if (index === 0) {
        state.lastEye = {
          width: sub.colorTexture.width,
          height: sub.colorTexture.height,
          viewport: {
            x: sub.viewport.x,
            y: sub.viewport.y,
            width: sub.viewport.width,
            height: sub.viewport.height,
          },
        };
      }
    }

    end_frame();
    const cpuMs = performance.now() - cpuStart;

    if (state.lastFrameTime) {
      const delta = time - state.lastFrameTime;
      if (delta > 0 && delta < 1000) pushRing(state.frameDeltas, delta);
    }
    state.lastFrameTime = time;
    pushRing(state.cpuMs, cpuMs);
    for (let index = 0; index < eyeThisFrame.length; index += 1) {
      pushRing(state.eyeMs[index], eyeThisFrame[index]);
    }
    state.frames += 1;
    if (state.frames <= 3 || state.frames % 10 === 0) updateStats();
  } catch (error) {
    showError(error);
    try {
      session.end();
    } catch {
      // ignore
    }
  }
}

async function enterVR() {
  clearError();
  if (state.session) return;
  if (!navigator.xr) {
    showError(new Error("navigator.xr is unavailable"));
    return;
  }
  if (!("XRGPUBinding" in window)) {
    showError(
      new Error(
        "XRGPUBinding is unavailable. Enable the browser's WebXR experiments/incubations flag and retry.",
      ),
    );
    return;
  }
  if (!navigator.gpu) {
    showError(new Error("navigator.gpu is unavailable"));
    return;
  }

  setStats("Requesting immersive-vr session…");
  let session = null;
  try {
    session = await navigator.xr.requestSession("immersive-vr", {
      requiredFeatures: ["webgpu", "local-floor"],
      optionalFeatures: ["bounded-floor", "hand-tracking"],
    });
    state.session = session;
    session.addEventListener("end", onSessionEnded);

    const device = await ensureXrDevice();
    const binding = new XRGPUBinding(session, device);
    state.binding = binding;

    const colorFormat = binding.getPreferredColorFormat();
    state.colorFormat = colorFormat;
    const configured = await probe_configure(colorFormat, state.depthFormat);
    log(`probe_configure: ${configured}`);
    log(`wgpu adapter: ${probe_adapter_info()}`);

    if (typeof binding.createProjectionLayer !== "function") {
      throw new Error("XRGPUBinding.createProjectionLayer() is unavailable");
    }
    const layer = binding.createProjectionLayer({
      colorFormat,
      depthStencilFormat: state.depthFormat,
    });
    state.layer = layer;
    session.updateRenderState({ layers: [layer] });
    state.refSpace = await session.requestReferenceSpace("local-floor");

    state.startedAt = performance.now();
    state.frames = 0;
    state.frameDeltas = [];
    state.cpuMs = [];
    state.eyeMs = [[], []];
    state.lastFrameTime = 0;
    state.lastEye = null;

    session.requestAnimationFrame(onXRFrame);
    enterButton.disabled = true;
    exitButton.disabled = false;
    setStats("XR session running…");
    if (session.supportedFrameRates) {
      log(`supportedFrameRates: ${Array.from(session.supportedFrameRates).join(", ")}`);
    }
  } catch (error) {
    showError(error);
    if (session) {
      try {
        await session.end();
      } catch {
        // ignore
      }
    }
    state.session = null;
    enterButton.disabled = false;
    exitButton.disabled = true;
  }
}

async function exitVR() {
  if (!state.session) return;
  try {
    await state.session.end();
  } catch (error) {
    showError(error);
  }
}

async function probeNow() {
  clearError();
  probeButton.disabled = true;
  try {
    await detect();
  } catch (error) {
    showError(error);
  } finally {
    probeButton.disabled = false;
  }
}

async function start() {
  enterButton.addEventListener("click", enterVR);
  exitButton.addEventListener("click", exitVR);
  probeButton.addEventListener("click", probeNow);

  try {
    await initWasm();
    const support = await detect();
    const ready = support.immersiveSupported && support.hasBinding && support.hasGpu;
    enterButton.disabled = !ready;

    // The official sample requests the XR-compatible adapter before the session.
    // Do the same eagerly when the runtime looks usable; enterVR() retries lazily.
    if (ready) {
      try {
        await ensureXrDevice();
        log("eager XR-compatible wgpu device ready");
      } catch (error) {
        const message = error && error.message ? error.message : String(error);
        log(`eager XR device failed (will retry on Enter VR): ${message}`);
      }
    }
  } catch (error) {
    showError(error);
    setPanel(`wasm init failed: ${error}`);
  }
}

// Narrow debug hook for headless verification of the adapter shim path.
globalThis.__lapsterProbe = {
  detect,
  ensureXrDevice,
  adapterInfo: probe_adapter_info,
  state,
  get shimCalls() {
    return shimCalls;
  },
};

start();
