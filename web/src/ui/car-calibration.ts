type CameraMode = "chase" | "bonnet" | "cockpit" | "isometric";
type PreviewMode = CameraMode | "orbit";

interface OrbitCameraState {
  yaw: number;
  pitch: number;
  distance: number;
  targetHeight: number;
}

interface CameraShot {
  eye: [number, number, number];
  target: [number, number, number];
  fovY: number;
}

interface DialOffsets {
  speed: [number, number, number];
  rpm: [number, number, number];
  gear: [number, number, number];
}

interface CollisionBoxState {
  half_width: number;
  half_length: number;
  center_x: number;
  center_z: number;
}

interface SteeringWheelState {
  position: [number, number, number];
  rotationDeg: [number, number, number];
  scale: number;
}

interface CarCalibrationViewer {
  set_camera_mode(mode: string): void;
  orbit_camera(): string;
  set_orbit_camera(yaw: number, pitch: number, distance: number, targetHeight: number): void;
  cockpit_camera(): string;
  set_cockpit_camera(eye: number[], target: number[], fovY: number): void;
  bonnet_camera(): string;
  set_bonnet_camera(eye: number[], target: number[], fovY: number): void;
  cockpit_dial_offsets(): string;
  set_cockpit_dial_offset(source: string, x: number, y: number, z: number): void;
  collision_box(): string;
  set_collision_box(
    halfWidth: number,
    halfLength: number,
    centerX: number,
    centerZ: number,
  ): void;
  set_collision_debug(enabled: boolean): void;
  set_collision_fill(enabled: boolean): void;
  collision_overlay?(): string;
  steering_wheel(): string;
  set_steering_wheel(position: number[], rotationDeg: number[], scale: number): void;
}

interface CarCalibrationOptions {
  collisionDebugDefault: boolean;
  getCameraMode(): CameraMode;
  setCameraMode(mode: CameraMode): void;
}

export interface CarCalibrationTool {
  open(): void;
  close(): void;
  toggle(): void;
  isOpen(): boolean;
  exportCalibration(): string;
  collisionDebugEnabled(): boolean;
  collisionFillEnabled(): boolean;
  refresh(): void;
}

const STYLE_ID = "lapster-car-calibration-style";
const PAD_WIDTH = 240;
const PAD_HEIGHT = 320;
const PAD_SCALE = 40;
const MIN_EXTENT = 0.1;
const SVG_NS = "http://www.w3.org/2000/svg";
const ORBIT_DEFAULT: OrbitCameraState = {
  yaw: 2.4,
  pitch: 0.35,
  distance: 6.5,
  targetHeight: 0.7,
};
const ORBIT_YAW_SENSITIVITY = 0.01;
const ORBIT_PITCH_SENSITIVITY = 0.01;
const ORBIT_ZOOM_SENSITIVITY = 0.001;

const STYLE = `
#car-calibration-open {
  position: fixed;
  right: 0;
  top: 50%;
  z-index: 31;
  min-width: 44px;
  padding: 6px 9px;
  border: 1px solid #3a4350;
  border-right: 0;
  border-radius: 4px 0 0 4px;
  background: rgba(8, 10, 13, 0.92);
  color: #38bdf8;
  font: 10px/1 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  letter-spacing: 0.1em;
  opacity: 0.82;
  transform: translateY(-50%);
  transition: transform 180ms ease, opacity 180ms ease, visibility 0s linear 0s;
  cursor: pointer;
}
#car-calibration-open:hover { background: #151a21; opacity: 1; }
body.car-calibration-open #car-calibration-open {
  visibility: hidden;
  opacity: 0;
  pointer-events: none;
  transform: translate(100%, -50%);
  transition: transform 180ms ease, opacity 180ms ease, visibility 0s linear 180ms;
}
#car-calibration {
  position: fixed;
  inset: 0 0 0 auto;
  z-index: 32;
  display: flex;
  flex-direction: column;
  width: min(400px, 96vw);
  border-left: 1px solid #2a303a;
  background: rgba(8, 10, 13, 0.98);
  color: #e6e8eb;
  font: 11px/1.4 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  overflow: hidden;
  visibility: hidden;
  transform: translateX(calc(100% + 8px));
  transition: transform 180ms ease, visibility 0s linear 180ms;
  box-shadow: -18px 0 48px rgba(0, 0, 0, 0.45);
}
#car-calibration.cal-open {
  visibility: visible;
  transform: translateX(0);
  transition: transform 180ms ease, visibility 0s;
}
#car-calibration .cal-head {
  position: relative;
  z-index: 2;
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin: 0;
  padding: 12px;
  border-bottom: 1px solid #2a303a;
  background: rgba(8, 10, 13, 0.98);
}
#car-calibration .cal-head h2 {
  margin: 0;
  font-size: 13px;
  letter-spacing: 0;
  text-transform: none;
}
#car-calibration .cal-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 0 12px 12px;
}
#car-calibration .cal-foot {
  position: relative;
  z-index: 3;
  display: grid;
  flex: none;
  gap: 6px;
  margin: 0;
  padding: 10px 12px calc(10px + env(safe-area-inset-bottom));
  border-top: 1px solid #2a303a;
  background: rgba(8, 10, 13, 0.98);
}
#car-calibration button,
#car-calibration select,
#car-calibration input,
#car-calibration textarea {
  border: 1px solid #3a4350;
  border-radius: 3px;
  background: #151a21;
  color: #e6e8eb;
  padding: 4px 6px;
  font: inherit;
  font-size: 10px;
}
#car-calibration button { cursor: pointer; }
#car-calibration button:hover { background: #1c2430; }
#car-calibration section {
  border-bottom: 1px solid #202630;
  padding: 0 0 10px;
}
#car-calibration section:last-child { border-bottom: 0; }
#car-calibration h3 {
  margin: 10px 0 6px;
  color: #8f9bab;
  font-size: 10px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
#car-calibration h4 {
  margin: 8px 0 4px;
  color: #cbd5e1;
  font-size: 10px;
  letter-spacing: 0.04em;
  text-transform: none;
}
#car-calibration .cal-grid {
  display: grid;
  gap: 5px;
}
#car-calibration .cal-field {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 96px;
  align-items: center;
  gap: 4px 8px;
}
#car-calibration .cal-field > span { min-width: 0; }
#car-calibration .cal-field input { width: 100%; min-width: 0; }
#car-calibration .cal-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  cursor: pointer;
}
#car-calibration .cal-toggle input {
  width: auto;
  margin: 0;
  padding: 0;
}
#car-calibration .cal-error {
  min-height: 0;
  margin: 4px 0 0;
  color: #f87171;
  font-size: 10px;
  line-height: 1.35;
}
#car-calibration .cal-error:empty { display: none; }
#car-calibration .cal-status {
  margin: 0;
  color: #8f9bab;
  font-size: 10px;
  line-height: 1.4;
}
#car-calibration .cal-status.error { color: #f87171; }
#car-calibration .cal-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
}
#car-calibration .cal-pad-wrap {
  display: grid;
  place-items: center;
  margin: 6px 0;
}
#car-calibration svg.cal-pad {
  width: 100%;
  max-width: 260px;
  height: auto;
  touch-action: none;
  user-select: none;
  border: 1px solid #2a303a;
  border-radius: 4px;
  background: #0b0f14;
}
#car-calibration .cal-pad text {
  fill: #6f7b8b;
  font: 8px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  user-select: none;
}
#car-calibration textarea.cal-export {
  width: 100%;
  min-height: 160px;
  resize: vertical;
  white-space: pre;
  font-size: 10px;
  line-height: 1.35;
}
@media (min-width: 900px) {
  body.car-calibration-open #hud {
    left: 12px;
  }
}
`;

function formatNumber(value: number, step = 0.01): string {
  if (!Number.isFinite(value)) return "0";
  if (step >= 1) return String(Math.round(value));
  return String(Number(value.toFixed(4)));
}

function round4(value: number): number {
  return Math.round(value * 10000) / 10000;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function finiteTriple(value: unknown): [number, number, number] | null {
  if (!Array.isArray(value) || value.length < 3) return null;
  const triple = [Number(value[0]), Number(value[1]), Number(value[2])];
  return triple.every((item) => Number.isFinite(item))
    ? (triple as [number, number, number])
    : null;
}

function parseShot(text: string): CameraShot {
  try {
    const parsed = JSON.parse(text);
    const eye = finiteTriple(parsed?.eye);
    const target = finiteTriple(parsed?.target);
    const fovY = Number(parsed?.fovY);
    if (eye && target && Number.isFinite(fovY)) {
      return { eye, target, fovY };
    }
  } catch {
    // Fall through to a safe default.
  }
  return { eye: [0, 0, 0], target: [0, 0, 1], fovY: 1 };
}

function parseDialOffsets(text: string): DialOffsets {
  const zero = (): [number, number, number] => [0, 0, 0];
  try {
    const parsed = JSON.parse(text);
    const speed = finiteTriple(parsed?.speed);
    const rpm = finiteTriple(parsed?.rpm);
    const gear = finiteTriple(parsed?.gear);
    if (speed && rpm && gear) {
      return { speed, rpm, gear };
    }
  } catch {
    // Fall through to zeros.
  }
  return { speed: zero(), rpm: zero(), gear: zero() };
}

function parseOrbitCamera(text: string): OrbitCameraState {
  try {
    const parsed = JSON.parse(text);
    const yaw = Number(parsed?.yaw);
    const pitch = Number(parsed?.pitch);
    const distance = Number(parsed?.distance);
    const targetHeight = Number(parsed?.targetHeight);
    if ([yaw, pitch, distance, targetHeight].every(Number.isFinite)) {
      return { yaw, pitch, distance, targetHeight };
    }
  } catch {
    // Fall through to a safe default.
  }
  return { ...ORBIT_DEFAULT };
}

function parseCollisionBox(text: string): CollisionBoxState {
  try {
    const parsed = JSON.parse(text);
    const half_width = Number(parsed?.halfWidth);
    const half_length = Number(parsed?.halfLength);
    const center_x = Number(parsed?.centerX);
    const center_z = Number(parsed?.centerZ);
    if ([half_width, half_length, center_x, center_z].every(Number.isFinite)) {
      return { half_width, half_length, center_x, center_z };
    }
  } catch {
    // Fall through to a safe default.
  }
  return { half_width: 0.9, half_length: 2.1, center_x: 0, center_z: 0 };
}

function parseSteeringWheel(text: string): SteeringWheelState {
  try {
    const parsed = JSON.parse(text);
    const position = finiteTriple(parsed?.position);
    const rotationDeg = finiteTriple(parsed?.rotationDeg);
    const scale = parsed?.scale === undefined ? 1 : Number(parsed?.scale);
    if (
      position &&
      rotationDeg &&
      Number.isFinite(scale) &&
      scale > 0
    ) {
      return { position, rotationDeg, scale };
    }
  } catch {
    // Fall through to the identity placement.
  }
  return { position: [0, 0, 0], rotationDeg: [0, 0, 0], scale: 1 };
}

function createNumberField(
  id: string,
  labelText: string,
  value: number,
  step: string,
  onInput: () => void,
): HTMLLabelElement {
  const label = document.createElement("label");
  label.className = "cal-field";
  const name = document.createElement("span");
  name.textContent = labelText;
  const input = document.createElement("input");
  input.id = id;
  input.type = "number";
  input.step = step;
  input.value = formatNumber(value, Number(step));
  input.addEventListener("input", onInput);
  label.htmlFor = id;
  label.append(name, input);
  return label;
}

function setError(element: HTMLElement, message: string): void {
  element.textContent = message;
}

export function setupCarCalibration(
  viewer: CarCalibrationViewer,
  options: CarCalibrationOptions,
): CarCalibrationTool {
  if (!document.querySelector(`#${STYLE_ID}`)) {
    const style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = STYLE;
    document.head.append(style);
  }

  const openButton = document.createElement("button");
  openButton.id = "car-calibration-open";
  openButton.type = "button";
  openButton.textContent = "CAL";
  openButton.title = "Open car calibration";
  openButton.setAttribute("aria-label", "Open car calibration");
  openButton.setAttribute("aria-controls", "car-calibration");
  openButton.setAttribute("aria-expanded", "false");

  const panel = document.createElement("aside");
  panel.id = "car-calibration";
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-modal", "false");
  panel.setAttribute("aria-label", "Car calibration");
  panel.setAttribute("aria-hidden", "true");

  const head = document.createElement("header");
  head.className = "cal-head";
  const title = document.createElement("h2");
  title.textContent = "Car calibration";
  const closeButton = document.createElement("button");
  closeButton.id = "car-calibration-close";
  closeButton.type = "button";
  closeButton.textContent = "Close";
  closeButton.title = "Close car calibration";
  closeButton.setAttribute("aria-label", "Close car calibration");
  head.append(title, closeButton);

  const body = document.createElement("div");
  body.className = "cal-body";

  // ---- Car cameras -------------------------------------------------------
  const cameraSection = document.createElement("section");
  const cameraHeading = document.createElement("h3");
  cameraHeading.textContent = "Car cameras";
  cameraSection.append(cameraHeading);

  let previewMode: PreviewMode = options.getCameraMode();
  let isPanelOpen = false;

  const modeSelect = document.createElement("select");
  modeSelect.id = "cal-camera-mode";
  modeSelect.setAttribute("aria-label", "Camera preview mode");
  const modeLabels: Record<PreviewMode, string> = {
    orbit: "Orbit / turntable",
    chase: "Chase",
    bonnet: "Bonnet",
    cockpit: "Cockpit",
    isometric: "Isometric",
  };
  for (const mode of ["orbit", "chase", "bonnet", "cockpit", "isometric"] as PreviewMode[]) {
    const option = document.createElement("option");
    option.value = mode;
    option.textContent = modeLabels[mode];
    modeSelect.append(option);
  }
  modeSelect.addEventListener("change", () => {
    const next = modeSelect.value as PreviewMode;
    previewMode = next;
    if (next === "orbit") {
      viewer.set_camera_mode("orbit");
      refreshOrbit();
    } else {
      options.setCameraMode(next);
    }
    updateOrbitVisibility();
    refreshExport();
  });
  const modeLabel = document.createElement("label");
  modeLabel.className = "cal-field";
  modeLabel.htmlFor = "cal-camera-mode";
  const modeName = document.createElement("span");
  modeName.textContent = "Preview mode";
  modeLabel.append(modeName, modeSelect);
  cameraSection.append(modeLabel);

  const bonnetGrid = document.createElement("div");
  bonnetGrid.className = "cal-grid";
  const cockpitGrid = document.createElement("div");
  cockpitGrid.className = "cal-grid";
  const bonnetError = document.createElement("p");
  bonnetError.className = "cal-error";
  bonnetError.id = "cal-bonnet-error";
  bonnetError.dataset.calError = "bonnet";
  bonnetError.setAttribute("role", "alert");
  const cockpitError = document.createElement("p");
  cockpitError.className = "cal-error";
  cockpitError.id = "cal-cockpit-error";
  cockpitError.dataset.calError = "cockpit";
  cockpitError.setAttribute("role", "alert");

  const inputs: Record<string, HTMLInputElement> = {};
  const register = (label: HTMLLabelElement) => {
    const input = label.querySelector("input");
    if (input) inputs[input.id] = input;
    return label;
  };

  const addShotFields = (
    prefix: "bonnet" | "cockpit",
    titleText: string,
    grid: HTMLElement,
    error: HTMLElement,
  ) => {
    const heading = document.createElement("h4");
    heading.textContent = titleText;
    cameraSection.append(heading);
    const apply = () => {
      const eye = [
        Number(inputs[`cal-${prefix}-eye-x`].value),
        Number(inputs[`cal-${prefix}-eye-y`].value),
        Number(inputs[`cal-${prefix}-eye-z`].value),
      ] as [number, number, number];
      const target = [
        Number(inputs[`cal-${prefix}-target-x`].value),
        Number(inputs[`cal-${prefix}-target-y`].value),
        Number(inputs[`cal-${prefix}-target-z`].value),
      ] as [number, number, number];
      const fovY = Number(inputs[`cal-${prefix}-fov-y`].value);
      if (![...eye, ...target, fovY].every(Number.isFinite)) {
        setError(error, `${prefix} camera values must be finite`);
        return;
      }
      if (fovY <= 0) {
        setError(error, `${prefix} camera fov_y must be positive`);
        return;
      }
      try {
        if (prefix === "bonnet") {
          viewer.set_bonnet_camera(eye, target, fovY);
        } else {
          viewer.set_cockpit_camera(eye, target, fovY);
        }
        setError(error, "");
        refreshExport();
      } catch (err) {
        setError(error, errorMessage(err));
      }
    };
    for (const axis of ["x", "y", "z"]) {
      grid.append(
        register(
          createNumberField(
            `cal-${prefix}-eye-${axis}`,
            `${titleText} eye ${axis.toUpperCase()}`,
            0,
            "0.01",
            apply,
          ),
        ),
      );
      grid.append(
        register(
          createNumberField(
            `cal-${prefix}-target-${axis}`,
            `${titleText} target ${axis.toUpperCase()}`,
            0,
            "0.01",
            apply,
          ),
        ),
      );
    }
    grid.append(
      register(
        createNumberField(
          `cal-${prefix}-fov-y`,
          `${titleText} FOV Y`,
          1,
          "0.01",
          apply,
        ),
      ),
    );
    cameraSection.append(grid, error);
  };

  addShotFields("bonnet", "Bonnet", bonnetGrid, bonnetError);
  addShotFields("cockpit", "Cockpit", cockpitGrid, cockpitError);

  // ---- Orbit / turntable -------------------------------------------------
  const orbitSection = document.createElement("section");
  orbitSection.id = "cal-orbit-section";
  const orbitHeading = document.createElement("h3");
  orbitHeading.textContent = "Orbit";
  const orbitHint = document.createElement("p");
  orbitHint.id = "cal-orbit-hint";
  orbitHint.className = "cal-status";
  orbitHint.textContent = "Drag the view to rotate the car · wheel to zoom";
  const orbitGrid = document.createElement("div");
  orbitGrid.className = "cal-grid";
  const orbitError = document.createElement("p");
  orbitError.className = "cal-error";
  orbitError.id = "cal-orbit-error";
  orbitError.dataset.calError = "orbit";
  orbitError.setAttribute("role", "alert");

  let orbitState: OrbitCameraState = parseOrbitCamera(viewer.orbit_camera());

  const applyOrbit = (next: OrbitCameraState, syncInputs: boolean): boolean => {
    if (![next.yaw, next.pitch, next.distance, next.targetHeight].every(Number.isFinite)) {
      setError(orbitError, "orbit camera values must be finite");
      return false;
    }
    try {
      viewer.set_orbit_camera(next.yaw, next.pitch, next.distance, next.targetHeight);
      orbitState = parseOrbitCamera(viewer.orbit_camera());
      setError(orbitError, "");
      if (syncInputs) syncOrbitInputs();
      return true;
    } catch (err) {
      setError(orbitError, errorMessage(err));
      return false;
    }
  };

  const applyOrbitInputs = () => {
    applyOrbit(
      {
        yaw: Number(inputs["cal-orbit-yaw"].value),
        pitch: Number(inputs["cal-orbit-pitch"].value),
        distance: Number(inputs["cal-orbit-distance"].value),
        targetHeight: Number(inputs["cal-orbit-target-height"].value),
      },
      false,
    );
  };

  const orbitFields: Array<[keyof OrbitCameraState, string, string, string]> = [
    ["yaw", "cal-orbit-yaw", "Yaw", "0.01"],
    ["pitch", "cal-orbit-pitch", "Pitch", "0.01"],
    ["distance", "cal-orbit-distance", "Distance", "0.05"],
    ["targetHeight", "cal-orbit-target-height", "Target height", "0.01"],
  ];
  for (const [key, id, labelText, step] of orbitFields) {
    orbitGrid.append(
      register(createNumberField(id, labelText, orbitState[key], step, applyOrbitInputs)),
    );
  }
  const orbitResetButton = document.createElement("button");
  orbitResetButton.id = "cal-orbit-reset";
  orbitResetButton.type = "button";
  orbitResetButton.textContent = "Reset view";
  orbitResetButton.title = "Reset orbit view";
  orbitResetButton.setAttribute("aria-label", "Reset orbit view");
  const orbitActions = document.createElement("div");
  orbitActions.className = "cal-actions";
  orbitActions.append(orbitResetButton);
  orbitSection.append(orbitHeading, orbitGrid, orbitActions, orbitHint, orbitError);
  orbitResetButton.addEventListener("click", () => {
    applyOrbit({ ...ORBIT_DEFAULT }, true);
  });

  body.append(orbitSection, cameraSection);

  // ---- Dash / dials ------------------------------------------------------
  const dashSection = document.createElement("section");
  const dashHeading = document.createElement("h3");
  dashHeading.textContent = "Dash / dials";
  const dashGrid = document.createElement("div");
  dashGrid.className = "cal-grid";
  const dashError = document.createElement("p");
  dashError.className = "cal-error";
  dashError.id = "cal-dash-error";
  dashError.dataset.calError = "dash";
  dashError.setAttribute("role", "alert");
  dashSection.append(dashHeading, dashGrid, dashError);

  for (const source of ["speed", "rpm", "gear"] as const) {
    const apply = () => {
      const x = Number(inputs[`cal-dash-${source}-x`].value);
      const y = Number(inputs[`cal-dash-${source}-y`].value);
      const z = Number(inputs[`cal-dash-${source}-z`].value);
      if (![x, y, z].every(Number.isFinite)) {
        setError(dashError, "dial offsets must be finite");
        return;
      }
      try {
        viewer.set_cockpit_dial_offset(source, x, y, z);
        setError(dashError, "");
        refreshExport();
      } catch (err) {
        setError(dashError, errorMessage(err));
      }
    };
    for (const axis of ["x", "y", "z"] as const) {
      dashGrid.append(
        register(
          createNumberField(
            `cal-dash-${source}-${axis}`,
            `${source[0].toUpperCase()}${source.slice(1)} offset ${axis.toUpperCase()}`,
            0,
            "0.005",
            apply,
          ),
        ),
      );
    }
  }
  body.append(dashSection);

  // ---- Collision box -----------------------------------------------------
  const collisionSection = document.createElement("section");
  const collisionHeading = document.createElement("h3");
  collisionHeading.textContent = "Collision box";
  const collisionGrid = document.createElement("div");
  collisionGrid.className = "cal-grid";
  const collisionError = document.createElement("p");
  collisionError.className = "cal-error";
  collisionError.id = "cal-collision-error";
  collisionError.dataset.calError = "collision";
  collisionError.setAttribute("role", "alert");

  let collisionState = parseCollisionBox(viewer.collision_box());
  let collisionDebugEnabled = options.collisionDebugDefault;
  let collisionFillEnabled = false;

  const wireframeToggle = document.createElement("input");
  wireframeToggle.id = "cal-collision-wireframe";
  wireframeToggle.type = "checkbox";
  wireframeToggle.checked = collisionDebugEnabled;
  wireframeToggle.title = "Show collision box wireframe";
  wireframeToggle.setAttribute("aria-label", "Collision box wireframe");
  const wireframeLabel = document.createElement("label");
  wireframeLabel.className = "cal-toggle";
  wireframeLabel.htmlFor = "cal-collision-wireframe";
  const wireframeText = document.createElement("span");
  wireframeText.textContent = "Wireframe";
  wireframeLabel.append(wireframeToggle, wireframeText);

  const fillToggle = document.createElement("input");
  fillToggle.id = "cal-collision-fill";
  fillToggle.type = "checkbox";
  fillToggle.checked = collisionFillEnabled;
  fillToggle.title = "Show semi-transparent collision box fill";
  fillToggle.setAttribute("aria-label", "Semi-transparent collision box fill");
  const fillLabel = document.createElement("label");
  fillLabel.className = "cal-toggle";
  fillLabel.htmlFor = "cal-collision-fill";
  const fillText = document.createElement("span");
  fillText.textContent = "Semi-transparent box";
  fillLabel.append(fillToggle, fillText);

  const collisionToggles = document.createElement("div");
  collisionToggles.className = "cal-grid";
  collisionToggles.append(wireframeLabel, fillLabel);

  wireframeToggle.addEventListener("change", () => {
    collisionDebugEnabled = wireframeToggle.checked;
    viewer.set_collision_debug(collisionDebugEnabled);
  });

  fillToggle.addEventListener("change", () => {
    collisionFillEnabled = fillToggle.checked;
    viewer.set_collision_fill(collisionFillEnabled);
  });

  function syncCollisionToggles(): void {
    wireframeToggle.checked = collisionDebugEnabled;
    fillToggle.checked = collisionFillEnabled;
  }

  const padWrap = document.createElement("div");
  padWrap.className = "cal-pad-wrap";
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.id = "cal-collision-pad";
  svg.setAttribute("class", "cal-pad");
  svg.setAttribute("viewBox", `0 0 ${PAD_WIDTH} ${PAD_HEIGHT}`);
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", "Top-down collision box pad");
  const padBack = document.createElementNS(SVG_NS, "rect");
  padBack.setAttribute("x", "0");
  padBack.setAttribute("y", "0");
  padBack.setAttribute("width", String(PAD_WIDTH));
  padBack.setAttribute("height", String(PAD_HEIGHT));
  padBack.setAttribute("fill", "#0b0f14");
  const centerLineX = document.createElementNS(SVG_NS, "line");
  centerLineX.setAttribute("x1", String(PAD_WIDTH / 2));
  centerLineX.setAttribute("x2", String(PAD_WIDTH / 2));
  centerLineX.setAttribute("y1", "0");
  centerLineX.setAttribute("y2", String(PAD_HEIGHT));
  centerLineX.setAttribute("stroke", "#1f2937");
  const centerLineZ = document.createElementNS(SVG_NS, "line");
  centerLineZ.setAttribute("x1", "0");
  centerLineZ.setAttribute("x2", String(PAD_WIDTH));
  centerLineZ.setAttribute("y1", String(PAD_HEIGHT / 2));
  centerLineZ.setAttribute("y2", String(PAD_HEIGHT / 2));
  centerLineZ.setAttribute("stroke", "#1f2937");
  const frontLabel = document.createElementNS(SVG_NS, "text");
  frontLabel.setAttribute("x", String(PAD_WIDTH / 2));
  frontLabel.setAttribute("y", "14");
  frontLabel.setAttribute("text-anchor", "middle");
  frontLabel.textContent = "FRONT (-Z)";
  const bodyRect = document.createElementNS(SVG_NS, "rect");
  bodyRect.id = "cal-collision-body";
  bodyRect.dataset.role = "body";
  bodyRect.setAttribute("fill", "rgba(56, 189, 248, 0.18)");
  bodyRect.setAttribute("stroke", "#38bdf8");
  bodyRect.setAttribute("stroke-width", "2");
  bodyRect.style.cursor = "move";
  svg.append(padBack, centerLineX, centerLineZ, bodyRect);

  const handleDefs = ["nw", "n", "ne", "e", "se", "s", "sw", "w"] as const;
  type HandleName = (typeof handleDefs)[number];
  const handleEls = new Map<HandleName, SVGRectElement>();
  const handleCursors: Record<HandleName, string> = {
    nw: "nwse-resize",
    n: "ns-resize",
    ne: "nesw-resize",
    e: "ew-resize",
    se: "nwse-resize",
    s: "ns-resize",
    sw: "nesw-resize",
    w: "ew-resize",
  };
  for (const handle of handleDefs) {
    const el = document.createElementNS(SVG_NS, "rect");
    el.id = `cal-collision-handle-${handle}`;
    el.dataset.handle = handle;
    el.setAttribute("width", "10");
    el.setAttribute("height", "10");
    el.setAttribute("rx", "2");
    el.setAttribute("fill", "#e6e8eb");
    el.setAttribute("stroke", "#0b0f14");
    el.style.cursor = handleCursors[handle];
    el.addEventListener("pointerdown", (event) => beginDrag(event as PointerEvent, handle));
    handleEls.set(handle, el);
    svg.append(el);
  }
  padWrap.append(svg);

  const applyCollision = (next: CollisionBoxState, syncInputs: boolean): boolean => {
    if (![next.half_width, next.half_length, next.center_x, next.center_z].every(Number.isFinite)) {
      setError(collisionError, "collision box values must be finite");
      return false;
    }
    if (next.half_width <= 0 || next.half_length <= 0) {
      setError(collisionError, "collision box half extents must be positive");
      return false;
    }
    try {
      viewer.set_collision_box(
        next.half_width,
        next.half_length,
        next.center_x,
        next.center_z,
      );
      collisionState = next;
      setError(collisionError, "");
      if (syncInputs) syncCollisionInputs();
      renderCollisionPad();
      refreshExport();
      return true;
    } catch (err) {
      setError(collisionError, errorMessage(err));
      return false;
    }
  };

  const applyCollisionInputs = () => {
    const next: CollisionBoxState = {
      half_width: Number(inputs["cal-collision-half-width"].value),
      half_length: Number(inputs["cal-collision-half-length"].value),
      center_x: Number(inputs["cal-collision-center-x"].value),
      center_z: Number(inputs["cal-collision-center-z"].value),
    };
    applyCollision(next, false);
  };

  const collisionFields: Array<[keyof CollisionBoxState, string, string]> = [
    ["half_width", "cal-collision-half-width", "Half width"],
    ["half_length", "cal-collision-half-length", "Half length"],
    ["center_x", "cal-collision-center-x", "Center X"],
    ["center_z", "cal-collision-center-z", "Center Z"],
  ];
  for (const [key, id, labelText] of collisionFields) {
    collisionGrid.append(
      register(
        createNumberField(
          id,
          labelText,
          collisionState[key],
          "0.01",
          applyCollisionInputs,
        ),
      ),
    );
  }
  collisionSection.append(
    collisionHeading,
    collisionGrid,
    collisionToggles,
    padWrap,
    collisionError,
  );
  body.append(collisionSection);

  // ---- Steering wheel ----------------------------------------------------
  const steeringSection = document.createElement("section");
  const steeringHeading = document.createElement("h3");
  steeringHeading.textContent = "Steering wheel";
  const steeringGrid = document.createElement("div");
  steeringGrid.className = "cal-grid";
  const steeringError = document.createElement("p");
  steeringError.className = "cal-error";
  steeringError.id = "cal-steering-error";
  steeringError.dataset.calError = "steering";
  steeringError.setAttribute("role", "alert");

  let steeringState = parseSteeringWheel(viewer.steering_wheel());

  const applySteering = (next: SteeringWheelState, syncInputs: boolean): boolean => {
    const values = [
      ...next.position,
      ...next.rotationDeg,
      next.scale,
    ];
    if (!values.every(Number.isFinite)) {
      setError(steeringError, "steering wheel values must be finite");
      return false;
    }
    if (next.scale <= 0) {
      setError(steeringError, "steering wheel scale must be positive");
      return false;
    }
    try {
      viewer.set_steering_wheel(next.position, next.rotationDeg, next.scale);
      steeringState = parseSteeringWheel(viewer.steering_wheel());
      setError(steeringError, "");
      if (syncInputs) syncSteeringInputs();
      refreshExport();
      return true;
    } catch (err) {
      setError(steeringError, errorMessage(err));
      return false;
    }
  };

  const applySteeringInputs = () => {
    applySteering(
      {
        position: [
          Number(inputs["cal-steering-position-x"].value),
          Number(inputs["cal-steering-position-y"].value),
          Number(inputs["cal-steering-position-z"].value),
        ],
        rotationDeg: [
          Number(inputs["cal-steering-rotation-x"].value),
          Number(inputs["cal-steering-rotation-y"].value),
          Number(inputs["cal-steering-rotation-z"].value),
        ],
        scale: Number(inputs["cal-steering-scale"].value),
      },
      false,
    );
  };

  const steeringFields: Array<[string, string, number, string]> = [
    ["cal-steering-position-x", "Position X (m)", steeringState.position[0], "0.01"],
    ["cal-steering-position-y", "Position Y (m)", steeringState.position[1], "0.01"],
    ["cal-steering-position-z", "Position Z (m)", steeringState.position[2], "0.01"],
    ["cal-steering-rotation-x", "Rotation X (deg)", steeringState.rotationDeg[0], "0.1"],
    ["cal-steering-rotation-y", "Rotation Y (deg)", steeringState.rotationDeg[1], "0.1"],
    ["cal-steering-rotation-z", "Rotation Z (deg)", steeringState.rotationDeg[2], "0.1"],
    ["cal-steering-scale", "Scale", steeringState.scale, "0.01"],
  ];
  for (const [id, labelText, value, step] of steeringFields) {
    steeringGrid.append(
      register(createNumberField(id, labelText, value, step, applySteeringInputs)),
    );
  }
  steeringSection.append(steeringHeading, steeringGrid, steeringError);
  body.append(steeringSection);

  // ---- Export ------------------------------------------------------------
  const exportSection = document.createElement("section");
  const exportHeading = document.createElement("h3");
  exportHeading.textContent = "Export";
  const exportOutput = document.createElement("textarea");
  exportOutput.id = "car-calibration-export";
  exportOutput.className = "cal-export";
  exportOutput.readOnly = true;
  exportOutput.spellcheck = false;
  exportOutput.setAttribute("aria-label", "Calibration JSON");
  exportOutput.dataset.role = "calibration-json";
  exportSection.append(exportHeading, exportOutput);
  body.append(exportSection);

  panel.append(head, body);

  const foot = document.createElement("div");
  foot.className = "cal-foot";
  const actions = document.createElement("div");
  actions.className = "cal-actions";
  const copyButton = document.createElement("button");
  copyButton.id = "cal-copy-json";
  copyButton.type = "button";
  copyButton.textContent = "Copy JSON";
  const downloadButton = document.createElement("button");
  downloadButton.id = "cal-download-json";
  downloadButton.type = "button";
  downloadButton.textContent = "Download calibration.json";
  actions.append(copyButton, downloadButton);
  const status = document.createElement("p");
  status.id = "car-calibration-status";
  status.className = "cal-status";
  status.setAttribute("aria-live", "polite");
  status.textContent = "Changes apply live";
  foot.append(actions, status);
  panel.append(foot);

  document.body.append(openButton, panel);

  function syncCollisionInputs(): void {
    for (const [key, id] of collisionFields) {
      inputs[id].value = formatNumber(collisionState[key], 0.01);
    }
  }

  function padX(x: number): number {
    return PAD_WIDTH / 2 + x * PAD_SCALE;
  }

  function padY(z: number): number {
    return PAD_HEIGHT / 2 + z * PAD_SCALE;
  }

  function renderCollisionPad(): void {
    const cx = padX(collisionState.center_x);
    const cz = padY(collisionState.center_z);
    const w = collisionState.half_width * PAD_SCALE * 2;
    const h = collisionState.half_length * PAD_SCALE * 2;
    const left = cx - w / 2;
    const top = cz - h / 2;
    const right = cx + w / 2;
    const bottom = cz + h / 2;
    bodyRect.setAttribute("x", String(left));
    bodyRect.setAttribute("y", String(top));
    bodyRect.setAttribute("width", String(w));
    bodyRect.setAttribute("height", String(h));
    const positions: Record<HandleName, [number, number]> = {
      nw: [left, top],
      n: [cx, top],
      ne: [right, top],
      e: [right, cz],
      se: [right, bottom],
      s: [cx, bottom],
      sw: [left, bottom],
      w: [left, cz],
    };
    for (const [name, [hx, hy]] of Object.entries(positions) as Array<
      [HandleName, [number, number]]
    >) {
      const el = handleEls.get(name);
      if (!el) continue;
      el.setAttribute("x", String(hx - 5));
      el.setAttribute("y", String(hy - 5));
    }
  }

  interface DragState {
    mode: "move" | HandleName;
    startClientX: number;
    startClientY: number;
    startBox: CollisionBoxState;
    rectWidth: number;
    rectHeight: number;
  }
  let drag: DragState | null = null;

  function onDragMove(event: PointerEvent): void {
    if (!drag) return;
    event.preventDefault();
    const dx =
      ((event.clientX - drag.startClientX) * (PAD_WIDTH / drag.rectWidth)) / PAD_SCALE;
    const dz =
      ((event.clientY - drag.startClientY) * (PAD_HEIGHT / drag.rectHeight)) / PAD_SCALE;
    const start = drag.startBox;
    const next: CollisionBoxState = { ...start };
    if (drag.mode === "move") {
      next.center_x = round4(start.center_x + dx);
      next.center_z = round4(start.center_z + dz);
    } else {
      const mode = drag.mode;
      if (mode.includes("e")) next.half_width = round4(Math.max(MIN_EXTENT, start.half_width + dx));
      if (mode.includes("w")) next.half_width = round4(Math.max(MIN_EXTENT, start.half_width - dx));
      if (mode.includes("s"))
        next.half_length = round4(Math.max(MIN_EXTENT, start.half_length + dz));
      if (mode.includes("n"))
        next.half_length = round4(Math.max(MIN_EXTENT, start.half_length - dz));
    }
    applyCollision(next, true);
  }

  function endDrag(event: PointerEvent): void {
    if (!drag) return;
    event.preventDefault();
    drag = null;
    window.removeEventListener("pointermove", onDragMove);
    window.removeEventListener("pointerup", endDrag);
    window.removeEventListener("pointercancel", endDrag);
  }

  function beginDrag(event: PointerEvent, mode: "move" | HandleName): void {
    if (event.button !== undefined && event.button !== 0) return;
    event.preventDefault();
    const rect = svg.getBoundingClientRect();
    drag = {
      mode,
      startClientX: event.clientX,
      startClientY: event.clientY,
      startBox: { ...collisionState },
      rectWidth: rect.width || PAD_WIDTH,
      rectHeight: rect.height || PAD_HEIGHT,
    };
    window.addEventListener("pointermove", onDragMove);
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
  }

  bodyRect.addEventListener("pointerdown", (event) => beginDrag(event as PointerEvent, "move"));

  function syncOrbitInputs(): void {
    for (const [key, id, , step] of orbitFields) {
      inputs[id].value = formatNumber(orbitState[key], Number(step));
    }
  }

  function refreshOrbit(): void {
    orbitState = parseOrbitCamera(viewer.orbit_camera());
    syncOrbitInputs();
    setError(orbitError, "");
  }

  function updateOrbitVisibility(): void {
    const active = previewMode === "orbit";
    orbitSection.hidden = !active;
    orbitSection.style.display = active ? "" : "none";
  }

  // ---- Orbit pointer / wheel input --------------------------------------
  const viewCanvas = document.querySelector<HTMLCanvasElement>("#view");
  const orbitActive = (): boolean => isPanelOpen && previewMode === "orbit";
  interface OrbitDragState {
    pointerId: number;
    startClientX: number;
    startClientY: number;
    startOrbit: OrbitCameraState;
  }
  let orbitDrag: OrbitDragState | null = null;

  function onOrbitDragMove(event: PointerEvent): void {
    if (!orbitDrag || !orbitActive()) return;
    if (orbitDrag.pointerId !== undefined && event.pointerId !== orbitDrag.pointerId) return;
    event.preventDefault();
    const dx = event.clientX - orbitDrag.startClientX;
    const dy = event.clientY - orbitDrag.startClientY;
    const start = orbitDrag.startOrbit;
    applyOrbit(
      {
        yaw: round4(start.yaw - dx * ORBIT_YAW_SENSITIVITY),
        pitch: round4(start.pitch - dy * ORBIT_PITCH_SENSITIVITY),
        distance: start.distance,
        targetHeight: start.targetHeight,
      },
      true,
    );
  }

  function stopOrbitDrag(): void {
    orbitDrag = null;
    window.removeEventListener("pointermove", onOrbitDragMove);
    window.removeEventListener("pointerup", endOrbitDrag);
    window.removeEventListener("pointercancel", endOrbitDrag);
  }

  function endOrbitDrag(event: PointerEvent): void {
    if (!orbitDrag) return;
    if (orbitDrag.pointerId !== undefined && event.pointerId !== orbitDrag.pointerId) return;
    event.preventDefault();
    stopOrbitDrag();
  }

  function beginOrbitDrag(event: PointerEvent): void {
    if (!orbitActive()) return;
    if (event.button !== undefined && event.button !== 0) return;
    event.preventDefault();
    orbitState = parseOrbitCamera(viewer.orbit_camera());
    orbitDrag = {
      pointerId: event.pointerId,
      startClientX: event.clientX,
      startClientY: event.clientY,
      startOrbit: { ...orbitState },
    };
    window.addEventListener("pointermove", onOrbitDragMove);
    window.addEventListener("pointerup", endOrbitDrag);
    window.addEventListener("pointercancel", endOrbitDrag);
  }

  function onOrbitWheel(event: WheelEvent): void {
    if (!orbitActive()) return;
    event.preventDefault();
    const current = parseOrbitCamera(viewer.orbit_camera());
    const factor = Math.exp(event.deltaY * ORBIT_ZOOM_SENSITIVITY);
    const distance = round4(Math.min(40, Math.max(1, current.distance * factor)));
    applyOrbit({ ...current, distance }, true);
  }

  if (viewCanvas) {
    viewCanvas.addEventListener("pointerdown", beginOrbitDrag);
    viewCanvas.addEventListener("wheel", onOrbitWheel, { passive: false });
  }

  function refreshShots(): void {
    const bonnet = parseShot(viewer.bonnet_camera());
    const cockpit = parseShot(viewer.cockpit_camera());
    for (const [prefix, shot] of [
      ["bonnet", bonnet],
      ["cockpit", cockpit],
    ] as const) {
      const axes = ["x", "y", "z"] as const;
      for (const [index, axis] of axes.entries()) {
        inputs[`cal-${prefix}-eye-${axis}`].value = formatNumber(shot.eye[index]);
        inputs[`cal-${prefix}-target-${axis}`].value = formatNumber(shot.target[index]);
      }
      inputs[`cal-${prefix}-fov-y`].value = formatNumber(shot.fovY);
    }
    setError(bonnetError, "");
    setError(cockpitError, "");
  }

  function refreshDash(): void {
    const offsets = parseDialOffsets(viewer.cockpit_dial_offsets());
    for (const source of ["speed", "rpm", "gear"] as const) {
      const values = offsets[source];
      for (const [index, axis] of (["x", "y", "z"] as const).entries()) {
        inputs[`cal-dash-${source}-${axis}`].value = formatNumber(values[index], 0.005);
      }
    }
    setError(dashError, "");
  }

  function refreshCollision(): void {
    collisionState = parseCollisionBox(viewer.collision_box());
    syncCollisionInputs();
    renderCollisionPad();
    setError(collisionError, "");
  }

  function syncSteeringInputs(): void {
    const position = steeringState.position;
    const rotation = steeringState.rotationDeg;
    for (const [index, axis] of (["x", "y", "z"] as const).entries()) {
      inputs[`cal-steering-position-${axis}`].value = formatNumber(position[index], 0.01);
      inputs[`cal-steering-rotation-${axis}`].value = formatNumber(rotation[index], 0.1);
    }
    inputs["cal-steering-scale"].value = formatNumber(steeringState.scale, 0.01);
  }

  function refreshSteering(): void {
    steeringState = parseSteeringWheel(viewer.steering_wheel());
    syncSteeringInputs();
    setError(steeringError, "");
  }

  function buildCalibration() {
    const cockpit = parseShot(viewer.cockpit_camera());
    const bonnet = parseShot(viewer.bonnet_camera());
    const dash = parseDialOffsets(viewer.cockpit_dial_offsets());
    const box = parseCollisionBox(viewer.collision_box());
    const steering = parseSteeringWheel(viewer.steering_wheel());
    return {
      cockpit_camera: {
        eye: cockpit.eye,
        target: cockpit.target,
        fov_y: cockpit.fovY,
      },
      bonnet_camera: {
        eye: bonnet.eye,
        target: bonnet.target,
        fov_y: bonnet.fovY,
      },
      dash: {
        speed: dash.speed,
        rpm: dash.rpm,
        gear: dash.gear,
      },
      collision_box: {
        half_width: box.half_width,
        half_length: box.half_length,
        center_x: box.center_x,
        center_z: box.center_z,
      },
      steering_wheel: {
        position: steering.position,
        rotation_deg: steering.rotationDeg,
        scale: steering.scale,
      },
    };
  }

  function exportCalibration(): string {
    const text = JSON.stringify(buildCalibration(), null, 2);
    exportOutput.value = text;
    return text;
  }

  function refreshExport(): void {
    exportOutput.value = JSON.stringify(buildCalibration(), null, 2);
  }

  function refresh(): void {
    if (!isPanelOpen) {
      previewMode = options.getCameraMode();
    }
    modeSelect.value = previewMode;
    updateOrbitVisibility();
    refreshOrbit();
    refreshShots();
    refreshDash();
    refreshCollision();
    refreshSteering();
    refreshExport();
  }

  function open(): void {
    if (isPanelOpen) {
      refresh();
      return;
    }
    isPanelOpen = true;
    previewMode = "orbit";
    modeSelect.value = "orbit";
    viewer.set_camera_mode("orbit");
    refresh();
    collisionDebugEnabled = true;
    collisionFillEnabled = false;
    viewer.set_collision_debug(true);
    viewer.set_collision_fill(false);
    syncCollisionToggles();
    document.body.classList.add("car-calibration-open");
    panel.classList.add("cal-open");
    panel.setAttribute("aria-hidden", "false");
    openButton.setAttribute("aria-expanded", "true");
    status.className = "cal-status";
    status.textContent = "Changes apply live";
    closeButton.focus({ preventScroll: true });
  }

  function close(): void {
    if (!isPanelOpen) return;
    isPanelOpen = false;
    if (previewMode === "orbit") {
      options.setCameraMode(options.getCameraMode());
    }
    previewMode = options.getCameraMode();
    modeSelect.value = previewMode;
    updateOrbitVisibility();
    if (orbitDrag) stopOrbitDrag();
    collisionDebugEnabled = options.collisionDebugDefault;
    collisionFillEnabled = false;
    viewer.set_collision_debug(options.collisionDebugDefault);
    viewer.set_collision_fill(false);
    syncCollisionToggles();
    document.body.classList.remove("car-calibration-open");
    panel.classList.remove("cal-open");
    panel.setAttribute("aria-hidden", "true");
    openButton.setAttribute("aria-expanded", "false");
    if (drag) {
      drag = null;
      window.removeEventListener("pointermove", onDragMove);
      window.removeEventListener("pointerup", endDrag);
      window.removeEventListener("pointercancel", endDrag);
    }
  }

  function toggle(): void {
    if (isPanelOpen) close();
    else open();
  }

  openButton.addEventListener("click", toggle);
  closeButton.addEventListener("click", close);

  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && isPanelOpen) {
      event.preventDefault();
      close();
    }
  });

  copyButton.addEventListener("click", async () => {
    const text = exportCalibration();
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        exportOutput.focus();
        exportOutput.select();
        document.execCommand("copy");
      }
      status.className = "cal-status";
      status.textContent = "Calibration JSON copied";
    } catch (error) {
      status.className = "cal-status error";
      status.textContent = `Copy failed: ${errorMessage(error)}`;
    }
  });

  downloadButton.addEventListener("click", () => {
    const text = exportCalibration();
    const blob = new Blob([text], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "calibration.json";
    document.body.append(anchor);
    anchor.click();
    anchor.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 0);
    status.className = "cal-status";
    status.textContent = "Downloaded calibration.json";
  });

  refresh();
  syncCollisionToggles();
  modeSelect.value = previewMode;

  return {
    open,
    close,
    toggle,
    isOpen: () => isPanelOpen,
    exportCalibration,
    collisionDebugEnabled: () => collisionDebugEnabled,
    collisionFillEnabled: () => collisionFillEnabled,
    refresh,
  };
}
