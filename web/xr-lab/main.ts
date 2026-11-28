// @ts-nocheck
// Lapster XR Lab (T1): pure WebGL2 + WebXR, deliberately not wired into the
// production wgpu renderer. See docs/spikes/vr-study.md.
//
// Objective: prove the WebGL2 XR baseline on PC and Quest-class Android:
// immersive-vr session, local-floor seated 6DoF, stereo views, controller
// poses, frame-rate query/request, and a flat 2D diagnostic panel.
// The WebGPU/XRGPUBinding probe is a capability check only; it does not render.

const canvas = document.querySelector("#view");
const hud = document.querySelector("#hud");
const hudToggle = document.querySelector("#hud-toggle");
const hudCollapse = document.querySelector("#hud-collapse");
const enterButton = document.querySelector("#enter");
const exitButton = document.querySelector("#exit");
const recenterButton = document.querySelector("#recenter");
const probeButton = document.querySelector("#probe");
const ffrToggle = document.querySelector("#ffr");
const errorBox = document.querySelector("#error");
const statusBox = document.querySelector("#status");

const text = (id, value) => {
  const element = document.querySelector(`#${id}`);
  if (element) element.textContent = value;
};
const setClass = (id, value) => {
  const element = document.querySelector(`#${id}`);
  if (element) element.className = value;
};

const identity = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
const RECENTER_MARKER_LOCAL = [0, 1.05, -1.6];

function mat4Mul(a, b) {
  const out = new Float32Array(16);
  for (let column = 0; column < 4; column += 1) {
    for (let row = 0; row < 4; row += 1) {
      out[column * 4 + row] =
        a[row] * b[column * 4] +
        a[4 + row] * b[column * 4 + 1] +
        a[8 + row] * b[column * 4 + 2] +
        a[12 + row] * b[column * 4 + 3];
    }
  }
  return out;
}

function mat4Translation(x, y, z) {
  const out = new Float32Array(identity);
  out[12] = x;
  out[13] = y;
  out[14] = z;
  return out;
}

function mat4Scale(x, y, z) {
  const out = new Float32Array(16);
  out[0] = x;
  out[5] = y;
  out[10] = z;
  out[15] = 1;
  return out;
}

function mat4RotationX(angle) {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  return new Float32Array([1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1]);
}

function mat4RotationY(angle) {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  return new Float32Array([c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]);
}

function mat4Perspective(fovY, aspect, near, far) {
  const f = 1 / Math.tan(fovY / 2);
  const nf = 1 / (near - far);
  return new Float32Array([
    f / aspect,
    0,
    0,
    0,
    0,
    f,
    0,
    0,
    0,
    0,
    (far + near) * nf,
    -1,
    0,
    0,
    2 * far * near * nf,
    0,
  ]);
}

function subtract(a, b) {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}
function cross(a, b) {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}
function dot(a, b) {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}
function normalize(a) {
  const length = Math.hypot(a[0], a[1], a[2]) || 1;
  return [a[0] / length, a[1] / length, a[2] / length];
}

function mat4LookAt(eye, target, up) {
  const z = normalize(subtract(eye, target));
  const x = normalize(cross(up, z));
  const y = cross(z, x);
  return new Float32Array([
    x[0], y[0], z[0], 0,
    x[1], y[1], z[1], 0,
    x[2], y[2], z[2], 0,
    -dot(x, eye), -dot(y, eye), -dot(z, eye), 1,
  ]);
}

let gl = null;
let program = null;
let attributes = { position: -1, normal: -1 };
let uniforms = {};
let geometry = null;

const VERTEX_SHADER = `#version 300 es
in vec3 aPosition;
in vec3 aNormal;
uniform mat4 uProjection;
uniform mat4 uView;
uniform mat4 uModel;
uniform float uShade;
out vec3 vNormal;
void main() {
  vec4 world = uModel * vec4(aPosition, 1.0);
  vNormal = mat3(uModel) * aNormal;
  gl_Position = uProjection * uView * world;
}`;

const FRAGMENT_SHADER = `#version 300 es
precision mediump float;
in vec3 vNormal;
uniform vec4 uColor;
uniform float uShade;
out vec4 outColor;
void main() {
  float light = 1.0;
  if (uShade > 0.5) {
    vec3 n = normalize(vNormal);
    float diffuse = max(dot(n, normalize(vec3(0.4, 0.9, 0.5))), 0.0);
    light = 0.42 + 0.58 * diffuse;
  }
  outColor = vec4(uColor.rgb * light, uColor.a);
}`;

function ensureGL() {
  if (gl) return gl;
  gl = canvas.getContext("webgl2", {
    alpha: false,
    antialias: true,
    depth: true,
    stencil: false,
    premultipliedAlpha: false,
    preserveDrawingBuffer: false,
    xrCompatible: true,
    powerPreference: "high-performance",
  });
  if (!gl) {
    throw new Error("WebGL2 is not available in this browser.");
  }
  return gl;
}

function compileShader(type, source) {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader);
    gl.deleteShader(shader);
    throw new Error(`Shader compile failed: ${log}`);
  }
  return shader;
}

function buildProgram() {
  const vertex = compileShader(gl.VERTEX_SHADER, VERTEX_SHADER);
  const fragment = compileShader(gl.FRAGMENT_SHADER, FRAGMENT_SHADER);
  program = gl.createProgram();
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.linkProgram(program);
  gl.deleteShader(vertex);
  gl.deleteShader(fragment);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    throw new Error(`Program link failed: ${gl.getProgramInfoLog(program)}`);
  }
  attributes = {
    position: gl.getAttribLocation(program, "aPosition"),
    normal: gl.getAttribLocation(program, "aNormal"),
  };
  uniforms = {
    projection: gl.getUniformLocation(program, "uProjection"),
    view: gl.getUniformLocation(program, "uView"),
    model: gl.getUniformLocation(program, "uModel"),
    color: gl.getUniformLocation(program, "uColor"),
    shade: gl.getUniformLocation(program, "uShade"),
  };
}

function createBoxGeometry() {
  const faces = [
    { n: [0, 0, 1], v: [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]] },
    { n: [0, 0, -1], v: [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]] },
    { n: [1, 0, 0], v: [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]] },
    { n: [-1, 0, 0], v: [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]] },
    { n: [0, 1, 0], v: [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]] },
    { n: [0, -1, 0], v: [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]] },
  ];
  const vertices = [];
  const indices = [];
  let base = 0;
  for (const face of faces) {
    for (const vertex of face.v) {
      vertices.push(vertex[0], vertex[1], vertex[2], face.n[0], face.n[1], face.n[2]);
    }
    indices.push(base, base + 1, base + 2, base, base + 2, base + 3);
    base += 4;
  }
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(vertices), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(attributes.position);
  gl.vertexAttribPointer(attributes.position, 3, gl.FLOAT, false, 24, 0);
  gl.enableVertexAttribArray(attributes.normal);
  gl.vertexAttribPointer(attributes.normal, 3, gl.FLOAT, false, 24, 12);
  const indexBuffer = gl.createBuffer();
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indexBuffer);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(indices), gl.STATIC_DRAW);
  gl.bindVertexArray(null);
  return { vao, count: indices.length };
}

function createLineGeometry(positions, mode) {
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(positions), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(attributes.position);
  gl.vertexAttribPointer(attributes.position, 3, gl.FLOAT, false, 0, 0);
  gl.disableVertexAttribArray(attributes.normal);
  gl.vertexAttrib3f(attributes.normal, 0, 1, 0);
  gl.bindVertexArray(null);
  return { vao, count: positions.length / 3, mode };
}

function gridPositions(extent, step) {
  const positions = [];
  for (let line = -extent; line <= extent; line += step) {
    positions.push(-extent, 0, line, extent, 0, line);
    positions.push(line, 0, -extent, line, 0, extent);
  }
  return positions;
}

function ringPositions(radius, segments) {
  const positions = [];
  for (let segment = 0; segment < segments; segment += 1) {
    const a = (segment / segments) * Math.PI * 2;
    const b = ((segment + 1) / segments) * Math.PI * 2;
    positions.push(Math.cos(a) * radius, Math.sin(a) * radius, 0);
    positions.push(Math.cos(b) * radius, Math.sin(b) * radius, 0);
  }
  return positions;
}

function buildGeometry() {
  geometry = {
    box: createBoxGeometry(),
    grid: createLineGeometry(gridPositions(40, 1), gl.LINES),
    wheel: createLineGeometry(ringPositions(0.19, 32), gl.LINES),
    column: createLineGeometry([-0.34, 0.74, -0.98, -0.34, 0.98, -0.72], gl.LINES),
    ray: createLineGeometry([0, 0, 0, 0, 0, -0.6], gl.LINES),
  };
}

function drawBox(model, color) {
  gl.uniformMatrix4fv(uniforms.model, false, model);
  gl.uniform4fv(uniforms.color, color);
  gl.uniform1f(uniforms.shade, 1);
  gl.bindVertexArray(geometry.box.vao);
  gl.drawElements(gl.TRIANGLES, geometry.box.count, gl.UNSIGNED_SHORT, 0);
}

function drawLines(lineGeometry, model, color) {
  gl.uniformMatrix4fv(uniforms.model, false, model);
  gl.uniform4fv(uniforms.color, color);
  gl.uniform1f(uniforms.shade, 0);
  gl.bindVertexArray(lineGeometry.vao);
  gl.drawArrays(lineGeometry.mode, 0, lineGeometry.count);
}

let carTransform = new Float32Array(identity);

function drawScene(projection, viewMatrix, frame, viewerPose) {
  gl.useProgram(program);
  gl.uniformMatrix4fv(uniforms.projection, false, projection);
  gl.uniformMatrix4fv(uniforms.view, false, viewMatrix);
  gl.enable(gl.DEPTH_TEST);
  gl.depthFunc(gl.LEQUAL);
  gl.enable(gl.CULL_FACE);
  gl.cullFace(gl.BACK);

  drawLines(geometry.grid, identity, [0.2, 0.3, 0.4, 1]);

  // Simple chassis and cockpit massing around the seated driver. Forward is -Z,
  // matching the lapster source frame (+Y up, -Z forward).
  const car = (model) => mat4Mul(carTransform, model);
  drawBox(car(mat4Mul(mat4Translation(0, 0.36, -0.2), mat4Scale(1.8, 0.5, 3.9))), [0.24, 0.4, 0.62, 1]);
  drawBox(car(mat4Mul(mat4Translation(0, 0.62, -1.9), mat4Scale(1.6, 0.12, 1.4))), [0.28, 0.45, 0.7, 1]);
  drawBox(car(mat4Mul(mat4Translation(0, 0.8, -1.05), mat4Scale(1.5, 0.16, 0.32))), [0.13, 0.16, 0.21, 1]);
  drawBox(car(mat4Mul(mat4Translation(0, 0.82, 0.72), mat4Scale(0.62, 0.95, 0.18))), [0.16, 0.19, 0.24, 1]);
  drawBox(car(mat4Mul(mat4Translation(-0.78, 0.42, -0.2), mat4Scale(0.24, 0.34, 3.3))), [0.17, 0.28, 0.45, 1]);
  drawBox(car(mat4Mul(mat4Translation(0.78, 0.42, -0.2), mat4Scale(0.24, 0.34, 3.3))), [0.17, 0.28, 0.45, 1]);
  for (const z of [-1.35, 1.3]) {
    for (const x of [-0.82, 0.82]) {
      drawBox(car(mat4Mul(mat4Translation(x, 0.3, z), mat4Scale(0.26, 0.56, 0.56))), [0.05, 0.06, 0.07, 1]);
    }
  }

  drawLines(geometry.column, carTransform, [0.38, 0.43, 0.48, 1]);
  drawLines(
    geometry.wheel,
    car(mat4Mul(mat4Translation(-0.34, 0.98, -0.72), mat4RotationX(-0.35))),
    [0.72, 0.78, 0.85, 1],
  );
  // Gaze-dwell recenter marker above the nose, in front of the driver.
  drawBox(
    car(mat4Mul(mat4Translation(...RECENTER_MARKER_LOCAL), mat4Scale(0.16, 0.16, 0.16))),
    [0.35, 0.95, 1, 1],
  );

  if (session && frame && viewerPose && referenceSpace) {
    for (const source of Array.from(session.inputSources)) {
      const color = source.handedness === "left" ? [0.2, 0.75, 1, 1] : [1, 0.55, 0.2, 1];
      if (source.gripSpace) {
        const pose = frame.getPose(source.gripSpace, referenceSpace);
        if (pose) {
          drawBox(mat4Mul(pose.transform.matrix, mat4Scale(0.06, 0.06, 0.16)), color);
        }
      }
      if (source.targetRaySpace) {
        const pose = frame.getPose(source.targetRaySpace, referenceSpace);
        if (pose) {
          drawLines(geometry.ray, pose.transform.matrix, color);
        }
      }
    }
  }
}

function clearFrame(width, height) {
  gl.disable(gl.SCISSOR_TEST);
  gl.viewport(0, 0, width, height);
  gl.clearColor(0.055, 0.08, 0.12, 1);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
}

// ---------------------------------------------------------------------------
// Session state

let session = null;
let referenceSpace = null;
let glLayer = null;
let immersiveSupported = false;
let previewActive = false;
let lastFrameTime = 0;
let emaFrameMs = 0;
let frameCounter = 0;
let currentFrame = null;
let pendingXRRecenter = false;

function setStatus(message, kind = "") {
  statusBox.textContent = message;
  statusBox.className = `status${kind ? ` ${kind}` : ""}`;
}

function showError(error) {
  const message = error && error.message ? error.message : String(error);
  errorBox.hidden = false;
  errorBox.textContent = message;
  setStatus(message, "error");
  console.error(error);
}

function isStandalone() {
  return (
    window.matchMedia?.("(display-mode: standalone)").matches === true ||
    window.matchMedia?.("(display-mode: fullscreen)").matches === true ||
    navigator.standalone === true
  );
}

function describeGamepads() {
  if (!navigator.getGamepads) return "Gamepad API unavailable.";
  const pads = Array.from(navigator.getGamepads()).filter(Boolean);
  if (!pads.length) return "No gamepads detected.";
  return pads
    .map((pad) => {
      const buttons = pad.buttons.filter((button) => button.pressed).length;
      const axes = Array.from(pad.axes)
        .map((axis) => axis.toFixed(2))
        .join(", ");
      return `#${pad.index} ${pad.id}\nmapping=${pad.mapping || "non-standard"} buttons=${buttons} axes=[${axes}]`;
    })
    .join("\n");
}

function describeInputs(inputSources, frame) {
  const sources = Array.from(inputSources || []);
  if (!sources.length) return "No XR input sources.";
  return sources
    .map((source, index) => {
      const parts = [source.handedness || "none", source.targetRayMode || "unknown"];
      if (source.profiles && source.profiles.length) parts.push(source.profiles[0]);
      if (frame && referenceSpace) {
        if (source.gripSpace && frame.getPose(source.gripSpace, referenceSpace)) parts.push("grip");
        if (source.targetRaySpace && frame.getPose(source.targetRaySpace, referenceSpace))
          parts.push("ray");
        if (source.gamepad) parts.push(`buttons=${source.gamepad.buttons.length}`);
      }
      return `#${index} ${parts.join(" · ")}`;
    })
    .join("\n");
}

function headPoseText(pose) {
  const position = pose.transform.position;
  const matrix = pose.transform.matrix;
  const forward = normalize([-matrix[8], -matrix[9], -matrix[10]]);
  const yaw = (Math.atan2(-forward[0], -forward[2]) * 180) / Math.PI;
  const pitch = (Math.asin(Math.max(-1, Math.min(1, forward[1]))) * 180) / Math.PI;
  const positionText = `${position.x.toFixed(2)}, ${position.y.toFixed(2)}, ${position.z.toFixed(2)} m`;
  const orientationText = `yaw ${yaw.toFixed(1)}° · pitch ${pitch.toFixed(1)}°`;
  return { positionText, orientationText };
}

function updateTiming(time) {
  if (lastFrameTime > 0) {
    const delta = time - lastFrameTime;
    if (delta > 0 && delta < 500) {
      emaFrameMs = emaFrameMs > 0 ? emaFrameMs * 0.9 + delta * 0.1 : delta;
    }
  }
  lastFrameTime = time;
  frameCounter += 1;
}

function frameTimeText() {
  if (!emaFrameMs) return "measuring…";
  return `${emaFrameMs.toFixed(2)} ms · ${(1000 / emaFrameMs).toFixed(1)} Hz callback`;
}

function applyFixedFoveation() {
  if (!glLayer) return;
  if (glLayer.fixedFoveation === null || glLayer.fixedFoveation === undefined) {
    text("ffr-value", "not supported");
    return;
  }
  glLayer.fixedFoveation = ffrToggle.checked ? 0.5 : 0;
  text("ffr-value", glLayer.fixedFoveation.toFixed(2));
}

function setupFrameRate(targetSession) {
  let rates = [];
  try {
    if (targetSession.supportedFrameRates) {
      rates = Array.from(targetSession.supportedFrameRates).map((rate) => Math.round(rate));
    }
  } catch (error) {
    text("rate-supported", `error: ${error.name}`);
  }
  text("rate-supported", rates.length ? `${rates.join(", ")} Hz` : "not exposed");

  if (typeof targetSession.frameRate === "number") {
    text("rate-current", `${targetSession.frameRate} Hz`);
  } else {
    text("rate-current", "not exposed");
  }

  if (typeof targetSession.updateTargetFrameRate !== "function") {
    text("rate-target", "updateTargetFrameRate unavailable");
    return;
  }

  const attempt = (rate, label) => {
    targetSession
      .updateTargetFrameRate(rate)
      .then(() => text("rate-target", `${rate} Hz (${label} accepted)`))
      .catch((error) => text("rate-target", `${rate} Hz rejected: ${error.name}`));
  };

  if (!rates.length || rates.includes(90)) {
    attempt(90, "90");
    return;
  }

  const fallback = rates.includes(72) ? 72 : Math.max(...rates);
  text("rate-target", `90 Hz not in supported rates; trying ${fallback} Hz`);
  attempt(fallback, "fallback");
}

function updateXRPanel(frame, pose, layer, eyeWidth, eyeHeight) {
  text("frame-time", frameTimeText());
  text(
    "eye-res",
    `${eyeWidth} × ${eyeHeight} per eye · fb ${layer.framebufferWidth} × ${layer.framebufferHeight}`,
  );
  const head = headPoseText(pose);
  text("head-pos", head.positionText);
  text("head-rot", head.orientationText);
  text("inputs", describeInputs(session.inputSources, frame));
  text("gamepads", describeGamepads());
  if (session && typeof session.frameRate === "number") {
    text("rate-current", `${session.frameRate} Hz`);
  }
}

function onXRFrame(time, frame) {
  if (!session || !referenceSpace) return;
  session.requestAnimationFrame(onXRFrame);

  const viewerPose = frame.getViewerPose(referenceSpace);
  if (!viewerPose) return;
  currentFrame = frame;

  if (pendingXRRecenter) {
    pendingXRRecenter = false;
    recenterXR();
  }
  updateGazeDwell(viewerPose, time);
  updateTiming(time);
  const layer = session.renderState.baseLayer;
  gl.bindFramebuffer(gl.FRAMEBUFFER, layer.framebuffer);
  clearFrame(layer.framebufferWidth, layer.framebufferHeight);

  let eyeWidth = 0;
  let eyeHeight = 0;
  for (const view of viewerPose.views) {
    const viewport = layer.getViewport(view);
    gl.viewport(viewport.x, viewport.y, viewport.width, viewport.height);
    eyeWidth = Math.max(eyeWidth, viewport.width);
    eyeHeight = Math.max(eyeHeight, viewport.height);
    drawScene(view.projectionMatrix, view.transform.inverse.matrix, frame, viewerPose);
  }
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);

  if (frameCounter % 8 === 0) {
    updateXRPanel(frame, viewerPose, layer, eyeWidth, eyeHeight);
  }
}

function onSessionEnd() {
  setStatus("VR session ended. Flat preview resumed.", "ready");
  text("session-state", "ended");
  text("head-pos", "flat preview — fixed camera");
  text("head-rot", "—");
  session = null;
  referenceSpace = null;
  glLayer = null;
  currentFrame = null;
  carTransform = new Float32Array(identity);
  pendingXRRecenter = false;
  dwellStartedAt = 0;
  dwellArmed = true;
  lastFrameTime = 0;
  emaFrameMs = 0;
  frameCounter = 0;
  enterButton.disabled = !(immersiveSupported && window.isSecureContext);
  exitButton.disabled = true;
  startPreview();
}

async function enterVR() {
  if (!navigator.xr) {
    showError(new Error("navigator.xr is unavailable; this browser does not expose WebXR."));
    return;
  }
  if (!window.isSecureContext) {
    showError(new Error("WebXR requires a secure context (HTTPS or localhost)."));
    return;
  }

  previewActive = false;
  errorBox.hidden = true;
  enterButton.disabled = true;
  setStatus("Requesting immersive-vr session…");

  try {
    ensureGL();
    await gl.makeXRCompatible();

    session = await navigator.xr.requestSession("immersive-vr", {
      requiredFeatures: ["local-floor"],
      optionalFeatures: [
        "bounded-floor",
        "hand-tracking",
        "layers",
        "high-fixed-foveation-level",
        "medium-fixed-foveation-level",
        "low-fixed-foveation-level",
      ],
    });

    glLayer = new XRWebGLLayer(session, gl, {
      alpha: false,
      depth: true,
      stencil: false,
      antialias: true,
      framebufferScaleFactor: 1,
      ignoreDepthValues: false,
    });
    session.updateRenderState({ baseLayer: glLayer });

    referenceSpace = await session.requestReferenceSpace("local-floor");
    session.addEventListener("end", onSessionEnd);
    session.addEventListener("select", () => recenterXR());
    session.addEventListener("inputsourceschange", () => {
      text("inputs", describeInputs(session?.inputSources, currentFrame));
    });
    referenceSpace.addEventListener("reset", () => {
      pendingXRRecenter = true;
      setStatus("Runtime recentered the reference space; aligning the car…", "ready");
    });

    setupFrameRate(session);
    applyFixedFoveation();

    setStatus("VR session running. Seated 6DoF on local-floor.", "ready");
    text("session-state", "running");
    text("frame-time", "measuring…");
    exitButton.disabled = false;
    previewActive = false;
    pendingXRRecenter = false;
    dwellStartedAt = 0;
    dwellArmed = true;
    lastFrameTime = 0;
    emaFrameMs = 0;
    frameCounter = 0;
    session.requestAnimationFrame(onXRFrame);
  } catch (error) {
    enterButton.disabled = !(immersiveSupported && window.isSecureContext);
    showError(error);
    if (session) {
      try {
        await session.end();
      } catch {
        // Session may already have ended.
      }
    }
    session = null;
    referenceSpace = null;
    glLayer = null;
    startPreview();
  }
}

async function exitVR() {
  if (!session) return;
  try {
    await session.end();
  } catch (error) {
    showError(error);
  }
}

// ---------------------------------------------------------------------------
// Flat preview (no XR session). Renders the same scene from a seated camera so
// the lab is useful on PC and so the WebGL2 path can be checked without a HMD.

const PREVIEW_EYE = [0, 1.32, 0.62];
const PREVIEW_TARGET = [0, 0.9, -6];
let previewEye = [...PREVIEW_EYE];
let previewTarget = [...PREVIEW_TARGET];

function resizePreviewCanvas() {
  const ratio = Math.min(window.devicePixelRatio || 1, 2);
  const width = Math.max(1, Math.floor(canvas.clientWidth * ratio));
  const height = Math.max(1, Math.floor(canvas.clientHeight * ratio));
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
}

function previewFrame(time) {
  if (!previewActive || session) return;
  requestAnimationFrame(previewFrame);
  if (!gl) return;

  updateTiming(time);
  resizePreviewCanvas();
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  clearFrame(gl.drawingBufferWidth, gl.drawingBufferHeight);

  const aspect = gl.drawingBufferWidth / gl.drawingBufferHeight;
  const projection = mat4Perspective((60 * Math.PI) / 180, aspect, 0.05, 200);
  const viewMatrix = mat4LookAt(previewEye, previewTarget, [0, 1, 0]);
  drawScene(projection, viewMatrix, null, null);

  if (frameCounter % 8 === 0) {
    text("frame-time", frameTimeText());
    text("eye-res", `${gl.drawingBufferWidth} × ${gl.drawingBufferHeight} (flat preview)`);
    text("head-pos", "flat preview — fixed camera");
    text("head-rot", "—");
    text("gamepads", describeGamepads());
  }
}

function startPreview() {
  if (previewActive) return;
  previewActive = true;
  lastFrameTime = 0;
  emaFrameMs = 0;
  frameCounter = 0;
  requestAnimationFrame(previewFrame);
}

// ---------------------------------------------------------------------------
// Recenter: one-shot reset/reposition from a HUD button, canvas double-tap,
// XR trigger, gaze dwell, or a runtime reference-space reset.

const DWELL_LOOK_COS = Math.cos((5 * Math.PI) / 180);
const DWELL_REARM_COS = Math.cos((8 * Math.PI) / 180);
const DWELL_MS = 1200;
let dwellStartedAt = 0;
let dwellArmed = true;

function markerWorldPosition() {
  const matrix = carTransform;
  const [x, y, z] = RECENTER_MARKER_LOCAL;
  return [
    matrix[0] * x + matrix[4] * y + matrix[8] * z + matrix[12],
    matrix[1] * x + matrix[5] * y + matrix[9] * z + matrix[13],
    matrix[2] * x + matrix[6] * y + matrix[10] * z + matrix[14],
  ];
}

function updateGazeDwell(viewerPose, time) {
  if (!viewerPose) return;
  const matrix = viewerPose.transform.matrix;
  const position = viewerPose.transform.position;
  const forward = normalize([-matrix[8], -matrix[9], -matrix[10]]);
  const marker = markerWorldPosition();
  const toMarker = normalize([
    marker[0] - position.x,
    marker[1] - position.y,
    marker[2] - position.z,
  ]);
  const facing = dot(forward, toMarker);
  if (!dwellArmed) {
    if (facing < DWELL_REARM_COS) dwellArmed = true;
    return;
  }
  if (facing < DWELL_LOOK_COS) {
    dwellStartedAt = 0;
    return;
  }
  if (!dwellStartedAt) dwellStartedAt = time;
  if (time - dwellStartedAt >= DWELL_MS) {
    dwellStartedAt = 0;
    dwellArmed = false;
    recenterXR();
  }
}

function recenterXR() {
  if (!session || !referenceSpace || !currentFrame) {
    setStatus("Recenter is waiting for the next VR frame.", "ready");
    return;
  }
  const pose = currentFrame.getViewerPose(referenceSpace);
  if (!pose) {
    setStatus("Recenter: viewer pose unavailable this frame.", "error");
    return;
  }
  const matrix = pose.transform.matrix;
  let forwardX = -matrix[8];
  let forwardZ = -matrix[10];
  const length = Math.hypot(forwardX, forwardZ);
  if (length < 1e-4) {
    forwardX = 0;
    forwardZ = -1;
  } else {
    forwardX /= length;
    forwardZ /= length;
  }
  const yaw = Math.atan2(-forwardX, -forwardZ);
  const position = pose.transform.position;
  carTransform = mat4Mul(
    mat4Translation(position.x + forwardX * 2, 0, position.z + forwardZ * 2),
    mat4RotationY(yaw),
  );
  dwellStartedAt = 0;
  dwellArmed = false;
  setStatus("Recentered: car placed 2 m ahead at floor level.", "ready");
}

function recenterFlat() {
  previewEye = [...PREVIEW_EYE];
  previewTarget = [...PREVIEW_TARGET];
  carTransform = new Float32Array(identity);
  dwellStartedAt = 0;
  dwellArmed = true;
  setStatus("Flat preview recentered: car centered ahead.", "ready");
}

function recenterView() {
  if (session) {
    recenterXR();
  } else {
    recenterFlat();
  }
}

// ---------------------------------------------------------------------------
// Support detection and the WebGPU/XRGPUBinding capability probe.

function mark(id, value, kind = "ok") {
  const element = document.querySelector(`#${id}`);
  if (!element) return;
  element.textContent = value;
  element.className = kind;
}

async function detectSupport() {
  const hasXR = !!navigator.xr;
  mark("support-xr", hasXR ? "available" : "unavailable", hasXR ? "ok" : "bad");
  mark("support-secure", window.isSecureContext ? "yes" : "no (HTTPS required)", window.isSecureContext ? "ok" : "bad");
  mark(
    "support-standalone",
    isStandalone() ? "yes (standalone/fullscreen)" : "no (browser tab)",
    isStandalone() ? "ok" : "warn",
  );
  mark(
    "support-pwa-hint",
    typeof window.getDigitalGoodsService === "function" ? "yes (installed PWA hint)" : "no",
    typeof window.getDigitalGoodsService === "function" ? "ok" : "warn",
  );
  mark("support-webgpu", "gpu" in navigator ? "navigator.gpu" : "no", "gpu" in navigator ? "ok" : "warn");
  mark(
    "support-xrgpu",
    "XRGPUBinding" in window ? "present" : "absent",
    "XRGPUBinding" in window ? "ok" : "warn",
  );
  mark("support-gamepad", "getGamepads" in navigator ? "available" : "unavailable", "getGamepads" in navigator ? "ok" : "bad");
  mark("support-hid", "hid" in navigator ? "available" : "unavailable", "hid" in navigator ? "ok" : "warn");

  const debugInfo = gl.getExtension("WEBGL_debug_renderer_info");
  const renderer = debugInfo ? gl.getParameter(debugInfo.UNMASKED_RENDERER_WEBGL) : "renderer hidden";
  mark("support-gl", `${gl.getParameter(gl.VERSION)} · ${renderer}`, "ok");

  if (!hasXR || typeof navigator.xr.isSessionSupported !== "function") {
    mark("support-immersive", "WebXR unavailable", "bad");
    enterButton.disabled = true;
    setStatus("WebGL2 flat preview. WebXR is unavailable here; enter VR on a headset or desktop XR runtime.", "ready");
    return;
  }

  try {
    immersiveSupported = await navigator.xr.isSessionSupported("immersive-vr");
    mark(
      "support-immersive",
      immersiveSupported ? "supported" : "not supported",
      immersiveSupported ? "ok" : "bad",
    );
    enterButton.disabled = !(immersiveSupported && window.isSecureContext);
    if (immersiveSupported) {
      setStatus("Ready. Click Enter VR, or inspect the flat preview first.", "ready");
    } else {
      setStatus(
        "navigator.xr is present but immersive-vr is not supported on this browser/device.",
        "error",
      );
    }
  } catch (error) {
    mark("support-immersive", `error: ${error.name}`, "bad");
    enterButton.disabled = true;
    showError(error);
  }
}

async function probeWebGPU() {
  const lines = [];
  lines.push(`navigator.gpu: ${"gpu" in navigator ? "present" : "absent"}`);
  lines.push(`XRGPUBinding: ${"XRGPUBinding" in window ? "present" : "absent"}`);
  lines.push(`WebGL2 renderer: ${gl.getParameter(gl.VERSION)}`);

  if (!navigator.gpu || typeof navigator.gpu.requestAdapter !== "function") {
    text("gpu-probe", lines.join("\n"));
    return;
  }

  try {
    const adapter = await navigator.gpu.requestAdapter({ xrCompatible: true });
    lines.push(`xrCompatible adapter: ${adapter ? "available" : "null"}`);
    if (adapter) {
      try {
        const info = adapter.info || (adapter.requestAdapterInfo ? await adapter.requestAdapterInfo() : null);
        if (info) {
          const summary = [info.vendor, info.architecture, info.device, info.description]
            .filter(Boolean)
            .join(" / ");
          if (summary) lines.push(`adapter: ${summary}`);
        }
      } catch {
        // Adapter info is optional.
      }
    }
  } catch (error) {
    lines.push(`requestAdapter error: ${error.name}: ${error.message}`);
  }

  text("gpu-probe", lines.join("\n"));
}

// ---------------------------------------------------------------------------
// Wiring

function wireUI() {
  enterButton.addEventListener("click", enterVR);
  exitButton.addEventListener("click", exitVR);
  recenterButton.addEventListener("click", recenterView);
  probeButton.addEventListener("click", probeWebGPU);
  ffrToggle.addEventListener("change", applyFixedFoveation);

  let lastCanvasTap = 0;
  canvas.addEventListener("pointerdown", (event) => {
    if (event.button > 0) return;
    const now = performance.now();
    if (now - lastCanvasTap < 350) {
      lastCanvasTap = 0;
      recenterView();
    } else {
      lastCanvasTap = now;
    }
  });

  hudCollapse.addEventListener("click", () => {
    hud.classList.add("collapsed");
    hudToggle.hidden = false;
    hudToggle.setAttribute("aria-expanded", "false");
  });
  hudToggle.addEventListener("click", () => {
    hud.classList.remove("collapsed");
    hudToggle.hidden = true;
    hudToggle.setAttribute("aria-expanded", "true");
  });

  window.addEventListener("gamepadconnected", () => text("gamepads", describeGamepads()));
  window.addEventListener("gamepaddisconnected", () => text("gamepads", describeGamepads()));
  window.addEventListener("resize", () => {
    if (!session) resizePreviewCanvas();
  });
}

async function main() {
  try {
    ensureGL();
    buildProgram();
    buildGeometry();
    wireUI();
    startPreview();
    text("gamepads", describeGamepads());
    await detectSupport();
  } catch (error) {
    showError(error);
  }
}

main();
