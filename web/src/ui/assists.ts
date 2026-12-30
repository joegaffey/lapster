import { BUILD_CHANNEL } from "../version.generated.ts";
import { setFpsCounterVisible } from "./fps.ts";
import { setupWheelControls } from "./wheel-panel.ts";
import { setupGamepadControls } from "./gamepad-panel.ts";
import {
  setupDrivingInputControls,
  type DrivingInputControlsController,
} from "./driving-input-panel.ts";
import type { DrivingInputPreference } from "../input/driving-input.ts";
import type { WheelFfb } from "../input/wheel-ffb.ts";
import type { GamepadManager } from "../input/gamepad.ts";
import type { CarCategory } from "../assets/types.ts";
import {
  DEFAULT_ASSIST_CATEGORY,
  DEFAULT_ASSIST_PROFILE,
  assistStorageKey,
  defaultAssistProfile,
  globalSettingsForStorage,
  resolveAssistProfile,
  type AssistProfile,
} from "./assists-defaults.ts";

export {
  ASSIST_FIELDS,
  DEFAULT_ASSIST_CATEGORY,
  DEFAULT_ASSIST_PROFILE,
  assistStorageKey,
  defaultAssistProfile,
  globalSettingsForStorage,
  resolveAssistProfile,
} from "./assists-defaults.ts";
export type { AssistProfile } from "./assists-defaults.ts";

export interface SettingsViewer {
  set_traction_control?(enabled: boolean): void;
  set_traction_strength?(strength: number): void;
  set_abs_control?(enabled: boolean): void;
  set_stability_control?(enabled: boolean): void;
  set_stability_strength?(strength: number): void;
  set_steering_sensitivity?(sensitivity: number): void;
  set_debug_lines_visible(visible: boolean): void;
  set_grass_texture_enabled?(enabled: boolean): void;
  set_grass_shader_enabled?(enabled: boolean): void;
  set_grass_distance?(distance: number): void;
  set_grass_density?(density: number): void;
  set_particle_quality?(quality: string): void;
  set_environment_shadow_mode(mode: string): void;
  set_car_shadow_mode(mode: string): void;
  set_time_of_day(hours: number): number;
  set_msaa_samples(requested: number): number;
  msaa_samples(): number;
}

export type AntiAliasing = "auto" | "off" | "2x" | "4x";
export type EnvironmentShadows = "high" | "hybrid" | "baked" | "off";
export type CarShadow = "dynamic" | "silhouette" | "off";
export type RenderScale = 1 | 0.85 | 0.75 | 0.67 | 0.5;
export type TyreEffects = "high" | "low" | "off";

const RENDER_SCALES: RenderScale[] = [1, 0.85, 0.75, 0.67, 0.5];

export interface AssistSettings {
  tc: boolean;
  tcStrength: number;
  abs: boolean;
  esc: boolean;
  escStrength: number;
  autoGears: boolean;
  autoClutch: boolean;
  directSteering: boolean;
  steeringSensitivity: number;
  steeringRate: number;
  debugLines: boolean;
  environmentShadows: EnvironmentShadows;
  carShadow: CarShadow;
  grassTexture: boolean;
  grassShader: boolean;
  grassDistance: number;
  grassAmount: number;
  timeOfDay: number;
  antiAliasing: AntiAliasing;
  fpsCounter: boolean;
  renderScale: RenderScale;
  saturation: number;
  tyreEffects: TyreEffects;
}

interface SettingsOptions {
  gameplay?: boolean;
  wheel?: WheelFfb;
  gamepad?: GamepadManager;
  drivingInput?: boolean;
  onDrivingInputChange?: (preference: DrivingInputPreference) => void;
  timeOfDay?: boolean;
  category?: CarCategory;
  onChange?: (settings: AssistSettings) => void;
  onRenderScale?: (scale: number) => void;
}

export interface SettingsController {
  get(): AssistSettings;
  update(patch: Partial<AssistSettings>): void;
  refresh(): void;
  reset(): void;
}

const DEV_BUILD = BUILD_CHANNEL === "dev";
const STORAGE_KEY = DEV_BUILD ? "lapster.settings.dev.v3" : "lapster.settings.v3";
const PREVIOUS_STORAGE_KEY = DEV_BUILD ? "lapster.settings.dev.v2" : "lapster.settings.v2";
const LEGACY_STORAGE_KEY = DEV_BUILD ? "" : "lapster.assists.v1";
const SETTINGS_STYLE_ID = "lapster-settings-style";

const DEFAULTS: AssistSettings = {
  ...DEFAULT_ASSIST_PROFILE,
  autoGears: true,
  autoClutch: true,
  directSteering: true,
  steeringRate: 6,
  debugLines: false,
  environmentShadows: "hybrid",
  carShadow: "dynamic",
  grassTexture: true,
  grassShader: false,
  grassDistance: 54,
  grassAmount: 1,
  timeOfDay: 15,
  antiAliasing: "auto",
  fpsCounter: false,
  renderScale: 1,
  saturation: 1.15,
  tyreEffects: "high",
};

const SETTINGS_STYLE = `
#assists-dialog {
  width: min(560px, calc(100vw - 24px));
  max-height: min(90vh, 760px);
  padding: 0;
  border: 1px solid #2a303a;
  border-radius: 4px;
  background: #0d1117;
  color: #e6e8eb;
  font: inherit;
  overflow: auto;
}
#assists-dialog::backdrop { background: rgba(0, 0, 0, 0.62); }
#assists-dialog .setup-header {
  position: sticky;
  top: 0;
  z-index: 2;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 16px;
  border-bottom: 1px solid #2a303a;
  background: #0d1117;
}
#assists-dialog .setup-header h2 { margin: 0; font-size: 14px; }
#assists-dialog button,
#assists-dialog select {
  border: 1px solid #3a4350;
  border-radius: 3px;
  background: #151a21;
  color: #e6e8eb;
  padding: 5px 8px;
  font: inherit;
  font-size: 11px;
}
#assists-dialog button { cursor: pointer; }
#assists-dialog button:hover { background: #1c2430; }
#assists-dialog .settings-tabs {
  display: flex;
  gap: 4px;
  padding: 8px 16px 0;
  border-bottom: 1px solid #202630;
}
#assists-dialog .settings-tab {
  border-bottom: 0;
  border-radius: 3px 3px 0 0;
  background: transparent;
  color: #8f9bab;
}
#assists-dialog .settings-tab[aria-selected="true"] {
  background: #151a21;
  color: #e6e8eb;
  border-color: #3a4350;
}
#assists-dialog .settings-panel[hidden] { display: none; }
#assists-dialog .assist-body { padding: 10px 16px 14px; }
#assists-dialog .assist-row {
  display: grid;
  grid-template-columns: 1fr auto;
  align-items: center;
  gap: 12px;
  padding: 6px 0;
  font-size: 11px;
}
#assists-dialog .assist-slider {
  display: grid;
  grid-template-columns: 1fr auto auto;
  align-items: center;
  gap: 8px;
  padding: 6px 0;
  font-size: 11px;
}
#assists-dialog .assist-slider input[type="range"] { grid-column: 1 / -1; width: 100%; accent-color: #38bdf8; }
#assists-dialog .assist-slider output { color: #8f9bab; }
#assists-dialog .assist-slider select { grid-column: 1 / -1; width: 100%; }
#assists-dialog .time-start { color: #8f9bab; }
#assists-dialog .setup-footer {
  position: sticky;
  bottom: 0;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid #2a303a;
  background: #0d1117;
}
#assists-dialog .setup-status { margin: 0; color: #8f9bab; font-size: 11px; }
#assists-dialog .setup-actions { display: flex; gap: 6px; }
@media (max-width: 720px) {
  #assists-dialog .assist-slider { grid-template-columns: 1fr auto; }
  #assists-dialog .assist-slider select { grid-column: 1 / -1; }
}
`;

function settingsDialogHtml(): string {
  return `
<dialog id="assists-dialog" aria-labelledby="assists-title">
  <header class="setup-header">
    <h2 id="assists-title">Settings</h2>
    <button id="assists-close" type="button">Close</button>
  </header>
  <div class="settings-tabs" role="tablist" aria-label="Settings sections">
    <button id="tab-gameplay" class="settings-tab" role="tab" aria-selected="true" aria-controls="settings-gameplay" data-tab="gameplay" type="button">Gameplay</button>
    <button id="tab-controls" class="settings-tab" role="tab" aria-selected="false" aria-controls="settings-controls" data-tab="controls" type="button">Controls</button>
    <button id="tab-audio" class="settings-tab" role="tab" aria-selected="false" aria-controls="settings-audio" data-tab="audio" type="button">Audio</button>
    <button id="tab-graphics" class="settings-tab" role="tab" aria-selected="false" aria-controls="settings-graphics" data-tab="graphics" type="button">Graphics</button>
  </div>
  <section id="settings-gameplay" class="settings-panel" role="tabpanel" aria-labelledby="tab-gameplay">
    <div class="assist-body">
      <div class="assist-row">
        <span>Traction control</span>
        <button id="tc-toggle" data-testid="tc-toggle" aria-pressed="true" type="button">TC: On</button>
      </div>
      <label class="assist-slider">
        <span>TC strength</span>
        <output id="tc-strength-value">50%</output>
        <input id="tc-strength" type="range" min="0" max="1" step="0.05" value="0.5" />
      </label>
      <div class="assist-row">
        <span>Anti-lock brakes</span>
        <button id="abs-toggle" data-testid="abs-toggle" aria-pressed="true" type="button">ABS: On</button>
      </div>
      <div class="assist-row">
        <span>Stability control</span>
        <button id="esc-toggle" data-testid="esc-toggle" aria-pressed="true" type="button">ESC: On</button>
      </div>
      <label class="assist-slider">
        <span>ESC strength</span>
        <output id="esc-strength-value">50%</output>
        <input id="esc-strength" type="range" min="0" max="1" step="0.05" value="0.5" />
      </label>
      <div class="assist-row">
        <span>Automatic gearbox</span>
        <button id="auto-gears-toggle" data-testid="auto-gears-toggle" aria-pressed="true" type="button">Auto gears: On</button>
      </div>
      <div class="assist-row">
        <span>Automatic clutch</span>
        <button id="auto-clutch-toggle" data-testid="auto-clutch-toggle" aria-pressed="true" type="button">Auto clutch: On</button>
      </div>
      <div class="assist-row">
        <span>Wheel direct steering</span>
        <button id="direct-steering-toggle" data-testid="direct-steering-toggle" aria-pressed="true" type="button">Wheel direct steering: On</button>
      </div>
      <label class="assist-slider">
        <span>Steering sensitivity</span>
        <output id="steering-sensitivity-value">100%</output>
        <input id="steering-sensitivity" type="range" min="0.25" max="2" step="0.05" value="1" />
      </label>
      <label class="assist-slider">
        <span>Steering rate</span>
        <output id="steering-rate-value">6.0 units/s</output>
        <input id="steering-rate" data-testid="steering-rate" type="range" min="0" max="20" step="0.5" value="6" />
      </label>
    </div>
  </section>
  <section id="settings-controls" class="settings-panel" role="tabpanel" aria-labelledby="tab-controls" hidden>
    <div class="assist-body">
      <div id="driving-input-controls"></div>
      <div id="gamepad-controls"></div>
      <div id="wheel-controls"></div>
    </div>
  </section>
  <section id="settings-audio" class="settings-panel" role="tabpanel" aria-labelledby="tab-audio" hidden>
    <div class="assist-body">
      <label class="assist-slider">
        <span>Opponent audio</span>
        <select id="ai-audio-voices" data-testid="ai-audio-voices">
          <option value="0">Off</option>
          <option value="1">1 car</option>
          <option value="2">2 cars</option>
          <option value="3">3 cars</option>
          <option value="4">4 cars</option>
          <option value="5">5 cars</option>
        </select>
      </label>
    </div>
  </section>
  <section id="settings-graphics" class="settings-panel" role="tabpanel" aria-labelledby="tab-graphics" hidden>
    <div class="assist-body">
      <label class="assist-slider">
        <span>Anti-aliasing</span>
        <output id="msaa-applied">—</output>
        <select id="msaa-mode">
          <option value="auto">Auto (4× desktop / 2× mobile)</option>
          <option value="off">Off</option>
          <option value="2x">2× MSAA</option>
          <option value="4x">4× MSAA</option>
        </select>
      </label>
      <label class="assist-slider">
        <span>Render scale</span>
        <output id="render-scale-value">100%</output>
        <select id="render-scale">
          <option value="1">100%</option>
          <option value="0.85">85%</option>
          <option value="0.75">75%</option>
          <option value="0.67">67%</option>
          <option value="0.5">50%</option>
        </select>
      </label>
      <div class="assist-row">
        <span>Output</span>
        <output id="render-resolution" data-testid="render-resolution">—</output>
      </div>
      <label class="assist-slider">
        <span>Color saturation</span>
        <output id="color-saturation-value">115%</output>
        <input id="color-saturation" type="range" min="0.75" max="2" step="0.05" value="1.15" />
      </label>
      <label class="assist-slider">
        <span>Tyre effects</span>
        <select id="tyre-effects">
          <option value="high">High</option>
          <option value="low">Low</option>
          <option value="off">Off</option>
        </select>
      </label>
      <label class="assist-slider">
        <span>Environment shadows</span>
        <select id="environment-shadows">
          <option value="baked">Static</option>
          <option value="hybrid">Static + near dynamic</option>
          <option value="high">Dynamic</option>
          <option value="off">Off</option>
        </select>
      </label>
      <label class="assist-slider">
        <span>Car shadow</span>
        <select id="car-shadow">
          <option value="dynamic">Dynamic</option>
          <option value="silhouette">Silhouette</option>
          <option value="off">Off</option>
        </select>
      </label>
      <div class="assist-row">
        <span>Grass texture</span>
        <button id="grass-texture-toggle" data-testid="grass-texture-toggle" aria-pressed="true" type="button">Texture: On</button>
      </div>
      <div class="assist-row">
        <span>Grass shader</span>
        <button id="grass-shader-toggle" data-testid="grass-shader-toggle" aria-pressed="false" type="button">Shader: Off</button>
      </div>
      <label class="assist-slider">
        <span>Grass distance</span>
        <output id="grass-distance-value">54 m</output>
        <input id="grass-distance" type="range" min="20" max="75" step="1" value="54" />
      </label>
      <label class="assist-slider">
        <span>Grass amount</span>
        <output id="grass-amount-value">100%</output>
        <input id="grass-amount" type="range" min="0" max="100" step="5" value="100" />
      </label>
      <div id="settings-time-of-day">
        <label class="assist-slider">
          <span>Time of day</span>
          <output id="time-of-day-value">15:00</output>
          <span class="time-start"></span>
          <input id="time-of-day" type="range" min="6" max="20" step="0.5" value="15" />
        </label>
        <div class="assist-row">
          <span>Apply lighting</span>
          <button id="time-of-day-apply" type="button">Apply</button>
        </div>
      </div>
      <div class="assist-row">
        <span>Debug overlay</span>
        <button id="debug-lines-toggle" aria-pressed="false" type="button">Debug: Off</button>
      </div>
      <div class="assist-row">
        <span>FPS counter</span>
        <button id="fps-counter-toggle" aria-pressed="false" type="button">FPS: Off</button>
      </div>
    </div>
  </section>
  <footer class="setup-footer">
    <p id="assists-status" class="setup-status" aria-live="polite">Changes apply live</p>
    <div class="setup-actions">
      <button id="assists-reset" type="button">Reset settings</button>
    </div>
  </footer>
</dialog>`;
}

function ensureSettingsUi(
  gameplay: boolean,
  hasWheel: boolean,
  hasGamepad: boolean,
  timeOfDay: boolean,
  drivingInput: boolean,
): void {
  if (!document.querySelector(`#${SETTINGS_STYLE_ID}`)) {
    const style = document.createElement("style");
    style.id = SETTINGS_STYLE_ID;
    style.textContent = SETTINGS_STYLE;
    document.head.append(style);
  }
  if (!document.querySelector("#assists-dialog")) {
    document.body.insertAdjacentHTML("beforeend", settingsDialogHtml());
  }
  let openButton = document.querySelector<HTMLButtonElement>("#assists-open");
  if (!openButton) {
    openButton = document.createElement("button");
    openButton.id = "assists-open";
    openButton.type = "button";
    openButton.textContent = "Settings";
    openButton.setAttribute("aria-haspopup", "dialog");
    const host = document.querySelector<HTMLElement>("#viewer-controls") ?? document.body;
    host.append(openButton);
  }
  if (!gameplay) {
    document.querySelector("#tab-gameplay")?.remove();
    document.querySelector("#settings-gameplay")?.remove();
  }
  if (!hasWheel && !hasGamepad && !drivingInput) {
    document.querySelector("#tab-controls")?.remove();
    document.querySelector("#settings-controls")?.remove();
  } else {
    if (!hasWheel) {
      document.querySelector("#wheel-controls")?.remove();
    }
    if (!hasGamepad) {
      document.querySelector("#gamepad-controls")?.remove();
    }
    if (!drivingInput) {
      document.querySelector("#driving-input-controls")?.remove();
    }
  }
  if (!timeOfDay) {
    document.querySelector("#settings-time-of-day")?.remove();
  }
  const selected = document.querySelector<HTMLButtonElement>(
    ".settings-tab[aria-selected='true']",
  );
  if (!selected) {
    const first = document.querySelector<HTMLButtonElement>(".settings-tab");
    first?.setAttribute("aria-selected", "true");
    const panel = first?.dataset.tab ? `#settings-${first.dataset.tab}` : null;
    if (panel) document.querySelector(panel)?.removeAttribute("hidden");
  }
}

function clamp(value: number, min: number, max: number, fallback: number): number {
  return Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback;
}

function sanitize(value: Partial<AssistSettings> | null): AssistSettings {
  const environmentShadows =
    value?.environmentShadows === "high" ||
    value?.environmentShadows === "hybrid" ||
    value?.environmentShadows === "baked" ||
    value?.environmentShadows === "off"
      ? value.environmentShadows
      : "hybrid";
  const carShadow =
    value?.carShadow === "dynamic" ||
    value?.carShadow === "silhouette" ||
    value?.carShadow === "off"
      ? value.carShadow
      : "dynamic";
  const tyreEffects =
    value?.tyreEffects === "low" || value?.tyreEffects === "off"
      ? value.tyreEffects
      : "high";
  return {
    tc: value?.tc !== false,
    tcStrength: clamp(value?.tcStrength ?? 0.5, 0, 1, 1),
    abs: value?.abs !== false,
    esc: value?.esc !== false,
    escStrength: clamp(value?.escStrength ?? 0.5, 0, 1, 1),
    autoGears: value?.autoGears !== false,
    autoClutch: value?.autoClutch !== false,
    directSteering: value?.directSteering !== false,
    steeringSensitivity: clamp(value?.steeringSensitivity ?? 1, 0.25, 2, 1),
    steeringRate: clamp(value?.steeringRate ?? 6, 0, 20, 6),
    debugLines: value?.debugLines === true,
    environmentShadows,
    carShadow,
    grassTexture: value?.grassTexture !== false,
    grassShader: value?.grassShader === true,
    grassDistance: clamp(value?.grassDistance ?? 54, 20, 75, 54),
    grassAmount: clamp(value?.grassAmount ?? 1, 0, 1, 1),
    timeOfDay: clamp(value?.timeOfDay ?? 15, 6, 20, 15),
    antiAliasing:
      value?.antiAliasing === "off" ||
      value?.antiAliasing === "2x" ||
      value?.antiAliasing === "4x"
        ? value.antiAliasing
        : "auto",
    fpsCounter: value?.fpsCounter === true,
    renderScale: RENDER_SCALES.includes(value?.renderScale as RenderScale)
      ? (value!.renderScale as RenderScale)
      : 1,
    saturation: clamp(value?.saturation ?? 1.15, 0.75, 2, 1.15),
    tyreEffects,
  };
}

function profileFromSettings(settings: AssistSettings): AssistProfile {
  return {
    tc: settings.tc,
    tcStrength: settings.tcStrength,
    abs: settings.abs,
    esc: settings.esc,
    escStrength: settings.escStrength,
    autoGears: settings.autoGears,
    autoClutch: settings.autoClutch,
    steeringSensitivity: settings.steeringSensitivity,
  };
}

function loadBase(): AssistSettings {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (stored) {
      return sanitize(JSON.parse(stored));
    }
    const previous = localStorage.getItem(PREVIOUS_STORAGE_KEY);
    if (previous) {
      const old = JSON.parse(previous) as Partial<AssistSettings> | null;
      if (old && typeof old === "object") {
        return sanitize(old);
      }
    }
    const legacy = LEGACY_STORAGE_KEY ? localStorage.getItem(LEGACY_STORAGE_KEY) : null;
    if (legacy) {
      const old = JSON.parse(legacy) as {
        shadows?: boolean;
        [key: string]: unknown;
      };
      return sanitize({
        ...(old as Partial<AssistSettings>),
        environmentShadows: old.shadows === false ? "off" : "hybrid",
        carShadow: old.shadows === false ? "off" : "dynamic",
      });
    }
    return { ...DEFAULTS };
  } catch {
    return { ...DEFAULTS };
  }
}

function load(category: CarCategory = DEFAULT_ASSIST_CATEGORY): AssistSettings {
  const base = loadBase();
  let stored: unknown = null;
  try {
    const raw = localStorage.getItem(assistStorageKey(category));
    stored = raw ? JSON.parse(raw) : null;
  } catch {
    stored = null;
  }
  return {
    ...base,
    ...resolveAssistProfile(defaultAssistProfile(category), category, stored),
  };
}

function save(settings: AssistSettings): void {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify(globalSettingsForStorage(settings)),
    );
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

function saveAssistProfile(
  category: CarCategory,
  settings: AssistSettings,
): void {
  try {
    localStorage.setItem(
      assistStorageKey(category),
      JSON.stringify(profileFromSettings(settings)),
    );
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

const MOBILE_QUERY = "(pointer: coarse), (max-width: 720px)";

function requestedSamples(settings: AssistSettings): number {
  if (settings.antiAliasing === "off") return 1;
  if (settings.antiAliasing === "2x") return 2;
  if (settings.antiAliasing === "4x") return 4;
  return window.matchMedia(MOBILE_QUERY).matches ? 2 : 4;
}

function formatTime(hours: number): string {
  const whole = Math.floor(hours);
  const minutes = Math.round((hours - whole) * 60);
  return `${String(whole).padStart(2, "0")}:${String(minutes).padStart(2, "0")}`;
}

export function setupAssistsDialog(
  viewer: SettingsViewer,
  options: SettingsOptions = {},
): SettingsController | null {
  const gameplay = options.gameplay !== false;
  const hasWheel = Boolean(options.wheel);
  const hasGamepad = Boolean(options.gamepad);
  const showTimeOfDay = options.timeOfDay !== false;
  const showDrivingInput = options.drivingInput === true;
  const category = options.category ?? DEFAULT_ASSIST_CATEGORY;
  ensureSettingsUi(
    gameplay,
    hasWheel,
    hasGamepad,
    showTimeOfDay,
    showDrivingInput,
  );

  const dialog = document.querySelector<HTMLDialogElement>("#assists-dialog");
  const openButton = document.querySelector<HTMLButtonElement>("#assists-open");
  const closeButton = document.querySelector<HTMLButtonElement>("#assists-close");
  const resetButton = document.querySelector<HTMLButtonElement>("#assists-reset");
  const tcToggle = document.querySelector<HTMLButtonElement>("#tc-toggle");
  const absToggle = document.querySelector<HTMLButtonElement>("#abs-toggle");
  const escToggle = document.querySelector<HTMLButtonElement>("#esc-toggle");
  const autoGearsToggle = document.querySelector<HTMLButtonElement>("#auto-gears-toggle");
  const autoClutchToggle = document.querySelector<HTMLButtonElement>("#auto-clutch-toggle");
  const directSteeringToggle = document.querySelector<HTMLButtonElement>("#direct-steering-toggle");
  const tcStrength = document.querySelector<HTMLInputElement>("#tc-strength");
  const escStrength = document.querySelector<HTMLInputElement>("#esc-strength");
  const steering = document.querySelector<HTMLInputElement>("#steering-sensitivity");
  const steeringRate = document.querySelector<HTMLInputElement>("#steering-rate");
  const debugToggle = document.querySelector<HTMLButtonElement>("#debug-lines-toggle");
  const fpsToggle = document.querySelector<HTMLButtonElement>("#fps-counter-toggle");
  const grassTextureToggle = document.querySelector<HTMLButtonElement>("#grass-texture-toggle");
  const grassShaderToggle = document.querySelector<HTMLButtonElement>("#grass-shader-toggle");
  const grassDistance = document.querySelector<HTMLInputElement>("#grass-distance");
  const grassDistanceValue = document.querySelector<HTMLOutputElement>("#grass-distance-value");
  const grassAmount = document.querySelector<HTMLInputElement>("#grass-amount");
  const grassAmountValue = document.querySelector<HTMLOutputElement>("#grass-amount-value");
  const environmentSelect = document.querySelector<HTMLSelectElement>("#environment-shadows");
  const carSelect = document.querySelector<HTMLSelectElement>("#car-shadow");
  const timeRange = document.querySelector<HTMLInputElement>("#time-of-day");
  const timeValue = document.querySelector<HTMLOutputElement>("#time-of-day-value");
  const timeApply = document.querySelector<HTMLButtonElement>("#time-of-day-apply");
  const msaa = document.querySelector<HTMLSelectElement>("#msaa-mode");
  const msaaApplied = document.querySelector<HTMLOutputElement>("#msaa-applied");
  const renderScaleSelect = document.querySelector<HTMLSelectElement>("#render-scale");
  const renderScaleValue = document.querySelector<HTMLOutputElement>("#render-scale-value");
  const renderResolution = document.querySelector<HTMLOutputElement>("#render-resolution");
  const saturation = document.querySelector<HTMLInputElement>("#color-saturation");
  const saturationValue = document.querySelector<HTMLOutputElement>("#color-saturation-value");
  const tyreEffects = document.querySelector<HTMLSelectElement>("#tyre-effects");
  const tcValue = document.querySelector<HTMLOutputElement>("#tc-strength-value");
  const escValue = document.querySelector<HTMLOutputElement>("#esc-strength-value");
  const steeringValue = document.querySelector<HTMLOutputElement>("#steering-sensitivity-value");
  const steeringRateValue = document.querySelector<HTMLOutputElement>("#steering-rate-value");
  const status = document.querySelector<HTMLElement>("#assists-status");
  if (
    !dialog ||
    !openButton ||
    !closeButton ||
    !resetButton ||
    !debugToggle ||
    !fpsToggle ||
    !grassTextureToggle ||
    !grassShaderToggle ||
    !grassDistance ||
    !grassDistanceValue ||
    !grassAmount ||
    !grassAmountValue ||
    !environmentSelect ||
    !carSelect ||
    (showTimeOfDay && (!timeRange || !timeValue || !timeApply)) ||
    !msaa ||
    !msaaApplied ||
    !renderScaleSelect ||
    !renderScaleValue ||
    !renderResolution ||
    !saturation ||
    !saturationValue ||
    !tyreEffects ||
    !status
  ) {
    return null;
  }
  if (
    gameplay &&
    (!tcToggle ||
      !absToggle ||
      !escToggle ||
       !autoGearsToggle ||
       !autoClutchToggle ||
       !directSteeringToggle ||
       !tcStrength ||
      !escStrength ||
      !steering ||
      !steeringRate ||
      !tcValue ||
      !escValue ||
      !steeringValue ||
      !steeringRateValue)
  ) {
    return null;
  }

  let settings = load(category);
  let actualMsaa = 1;
  let appliedEnvironment: "high" | "hybrid" | "baked" | "off" = "high";

  if (options.wheel) {
    const wheelHost = document.querySelector<HTMLElement>("#wheel-controls");
    if (wheelHost) {
      setupWheelControls(options.wheel, wheelHost);
    }
  }
  if (options.gamepad) {
    const gamepadHost = document.querySelector<HTMLElement>("#gamepad-controls");
    if (gamepadHost) {
      setupGamepadControls(options.gamepad, gamepadHost);
    }
  }
  let drivingInputControls: DrivingInputControlsController | null = null;
  if (showDrivingInput) {
    const drivingInputHost = document.querySelector<HTMLElement>(
      "#driving-input-controls",
    );
    if (drivingInputHost) {
      drivingInputControls = setupDrivingInputControls(drivingInputHost, {
        wheel: options.wheel,
        gamepad: options.gamepad,
        onChange: options.onDrivingInputChange,
      });
    }
  }

  const applyAssists = () => {
    if (!gameplay) return;
    viewer.set_traction_control?.(settings.tc);
    viewer.set_traction_strength?.(settings.tcStrength);
    viewer.set_abs_control?.(settings.abs);
    viewer.set_stability_control?.(settings.esc);
    viewer.set_stability_strength?.(settings.escStrength);
    viewer.set_steering_sensitivity?.(settings.steeringSensitivity);
    saveAssistProfile(category, settings);
  };

  const applyModes = () => {
    appliedEnvironment = settings.environmentShadows;
    viewer.set_environment_shadow_mode(appliedEnvironment);
    viewer.set_car_shadow_mode(settings.carShadow);
  };

  const applySaturation = () => {
    const view = document.querySelector<HTMLCanvasElement>("#view");
    if (view) {
      view.style.filter =
        settings.saturation === 1 ? "" : `saturate(${settings.saturation})`;
    }
  };

  const updateRenderResolution = () => {
    const view = document.querySelector<HTMLCanvasElement>("#view");
    renderResolution.textContent = view ? `${view.width}×${view.height}` : "—";
  };

  const apply = () => {
    applyAssists();
    applyModes();
    applySaturation();
    viewer.set_debug_lines_visible(settings.debugLines);
    viewer.set_grass_texture_enabled?.(settings.grassTexture);
    viewer.set_grass_shader_enabled?.(settings.grassShader);
    viewer.set_grass_distance?.(settings.grassDistance);
    viewer.set_grass_density?.(settings.grassAmount);
    viewer.set_particle_quality?.(settings.tyreEffects);
    setFpsCounterVisible(settings.fpsCounter);
    actualMsaa = viewer.set_msaa_samples(requestedSamples(settings));
    options.onRenderScale?.(settings.renderScale);
    updateRenderResolution();
    options.onChange?.({ ...settings });
    save(settings);
  };

  const refresh = () => {
    drivingInputControls?.refresh();
    if (gameplay && tcToggle && absToggle && escToggle && autoGearsToggle && autoClutchToggle && directSteeringToggle && tcStrength && escStrength && steering && steeringRate && tcValue && escValue && steeringValue && steeringRateValue) {
      tcToggle.textContent = settings.tc ? "TC: On" : "TC: Off";
      tcToggle.setAttribute("aria-pressed", String(settings.tc));
      absToggle.textContent = settings.abs ? "ABS: On" : "ABS: Off";
      absToggle.setAttribute("aria-pressed", String(settings.abs));
      escToggle.textContent = settings.esc ? "ESC: On" : "ESC: Off";
      escToggle.setAttribute("aria-pressed", String(settings.esc));
      autoGearsToggle.textContent = settings.autoGears ? "Auto gears: On" : "Auto gears: Off";
      autoGearsToggle.setAttribute("aria-pressed", String(settings.autoGears));
      autoClutchToggle.textContent = settings.autoClutch ? "Auto clutch: On" : "Auto clutch: Off";
      autoClutchToggle.setAttribute("aria-pressed", String(settings.autoClutch));
      directSteeringToggle.textContent = settings.directSteering
        ? "Wheel direct steering: On"
        : "Wheel direct steering: Off";
      directSteeringToggle.setAttribute("aria-pressed", String(settings.directSteering));
      tcStrength.value = String(settings.tcStrength);
      escStrength.value = String(settings.escStrength);
      steering.value = String(settings.steeringSensitivity);
      steeringRate.value = String(settings.steeringRate);
      tcValue.textContent = `${Math.round(settings.tcStrength * 100)}%`;
      escValue.textContent = `${Math.round(settings.escStrength * 100)}%`;
      steeringValue.textContent = `${Math.round(settings.steeringSensitivity * 100)}%`;
      steeringRateValue.textContent = `${settings.steeringRate.toFixed(1)} units/s`;
    }
    debugToggle.textContent = settings.debugLines ? "Debug: On" : "Debug: Off";
    debugToggle.setAttribute("aria-pressed", String(settings.debugLines));
    fpsToggle!.textContent = settings.fpsCounter ? "FPS: On" : "FPS: Off";
    fpsToggle!.setAttribute("aria-pressed", String(settings.fpsCounter));
    grassTextureToggle!.textContent = settings.grassTexture ? "Texture: On" : "Texture: Off";
    grassTextureToggle!.setAttribute("aria-pressed", String(settings.grassTexture));
    grassShaderToggle!.textContent = settings.grassShader ? "Shader: On" : "Shader: Off";
    grassShaderToggle!.setAttribute("aria-pressed", String(settings.grassShader));
    grassDistance!.value = String(settings.grassDistance);
    grassDistanceValue!.textContent = `${Math.round(settings.grassDistance)} m`;
    grassAmount!.value = String(Math.round(settings.grassAmount * 100));
    grassAmountValue!.textContent = `${Math.round(settings.grassAmount * 100)}%`;
    environmentSelect.value = settings.environmentShadows;
    carSelect.value = settings.carShadow;
    if (timeRange && timeValue) {
      timeRange.value = String(settings.timeOfDay);
      timeValue.textContent = formatTime(settings.timeOfDay);
    }
    msaa.value = settings.antiAliasing;
    renderScaleSelect!.value = String(settings.renderScale);
    renderScaleValue!.textContent = `${Math.round(settings.renderScale * 100)}%`;
    updateRenderResolution();
    saturation!.value = String(settings.saturation);
    saturationValue!.textContent = `${Math.round(settings.saturation * 100)}%`;
    tyreEffects!.value = settings.tyreEffects;
    const requested = requestedSamples(settings);
    const fallback = requested !== 1 && actualMsaa < requested;
    msaaApplied.textContent =
      settings.antiAliasing === "auto"
        ? `Auto — ${actualMsaa}×${fallback ? " (fallback)" : ""}`
        : actualMsaa === 1 && requested !== 1
          ? `${requested}× unavailable — 1×`
          : `${actualMsaa}×`;
  };

  if (showTimeOfDay) {
    viewer.set_time_of_day(settings.timeOfDay);
  }
  apply();
  refresh();

  const resetAll = () => {
    settings = {
      ...DEFAULTS,
      ...defaultAssistProfile(category),
    };
    if (showTimeOfDay) {
      viewer.set_time_of_day(settings.timeOfDay);
    }
    drivingInputControls?.reset();
    apply();
    refresh();
    try {
      localStorage.removeItem(STORAGE_KEY);
      localStorage.removeItem(PREVIOUS_STORAGE_KEY);
      localStorage.removeItem(LEGACY_STORAGE_KEY);
    } catch {
      // Ignore storage failures.
    }
    status.textContent = "Reset to defaults";
  };

  const controller: SettingsController = {
    get: () => ({ ...settings }),
    update: (patch) => {
      const timeChanged = patch.timeOfDay !== undefined;
      settings = sanitize({ ...settings, ...patch });
      if (showTimeOfDay && timeChanged) {
        viewer.set_time_of_day(settings.timeOfDay);
      }
      apply();
      refresh();
      status.textContent = "Saved";
    },
    refresh,
    reset: resetAll,
  };

  const setTab = (tab: string) => {
    for (const button of dialog.querySelectorAll<HTMLButtonElement>(".settings-tab")) {
      const selected = button.dataset.tab === tab;
      button.setAttribute("aria-selected", String(selected));
      button.tabIndex = selected ? 0 : -1;
    }
    for (const panel of dialog.querySelectorAll<HTMLElement>(".settings-panel")) {
      panel.toggleAttribute("hidden", panel.id !== `settings-${tab}`);
    }
  };
  for (const button of dialog.querySelectorAll<HTMLButtonElement>(".settings-tab")) {
    button.addEventListener("click", () => setTab(button.dataset.tab ?? "gameplay"));
  }
  dialog.querySelector(".settings-tabs")?.addEventListener("keydown", (event) => {
    const keyboard = event as KeyboardEvent;
    if (keyboard.key !== "ArrowLeft" && keyboard.key !== "ArrowRight") return;
    keyboard.preventDefault();
    const tabs = [...dialog.querySelectorAll<HTMLButtonElement>(".settings-tab")];
    if (tabs.length === 0) return;
    const current = tabs.findIndex((tab) => tab.getAttribute("aria-selected") === "true");
    const delta = keyboard.key === "ArrowRight" ? 1 : -1;
    const next = tabs[(current + delta + tabs.length) % tabs.length];
    setTab(next.dataset.tab ?? tabs[0].dataset.tab ?? "graphics");
    next.focus();
  });
  setTab(
    gameplay
      ? "gameplay"
      : hasWheel || hasGamepad || showDrivingInput
        ? "controls"
        : "graphics",
  );

  if (gameplay) {
    tcToggle!.addEventListener("click", () => {
      settings.tc = !settings.tc;
      apply();
      refresh();
      status.textContent = "Saved";
    });
    absToggle!.addEventListener("click", () => {
      settings.abs = !settings.abs;
      apply();
      refresh();
      status.textContent = "Saved";
    });
    escToggle!.addEventListener("click", () => {
      settings.esc = !settings.esc;
      apply();
      refresh();
      status.textContent = "Saved";
    });
    autoGearsToggle!.addEventListener("click", () => {
      settings.autoGears = !settings.autoGears;
      apply();
      refresh();
      status.textContent = "Saved";
    });
    autoClutchToggle!.addEventListener("click", () => {
      settings.autoClutch = !settings.autoClutch;
      apply();
      refresh();
      status.textContent = "Saved";
    });
    directSteeringToggle!.addEventListener("click", () => {
      settings.directSteering = !settings.directSteering;
      apply();
      refresh();
      status.textContent = "Saved";
    });
    tcStrength!.addEventListener("input", () => {
      settings.tcStrength = Number(tcStrength!.value);
      apply();
      refresh();
      status.textContent = "Saved";
    });
    escStrength!.addEventListener("input", () => {
      settings.escStrength = Number(escStrength!.value);
      apply();
      refresh();
      status.textContent = "Saved";
    });
    steering!.addEventListener("input", () => {
      settings.steeringSensitivity = Number(steering!.value);
      apply();
      refresh();
      status.textContent = "Saved";
    });
    steeringRate!.addEventListener("input", () => {
      settings.steeringRate = Number(steeringRate!.value);
      apply();
      refresh();
      status.textContent = "Saved";
    });
  }

  environmentSelect.addEventListener("change", () => {
    settings.environmentShadows = environmentSelect.value as EnvironmentShadows;
    applyModes();
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  carSelect.addEventListener("change", () => {
    settings.carShadow = carSelect.value as CarShadow;
    applyModes();
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  if (timeRange && timeValue && timeApply) {
    timeRange.addEventListener("input", () => {
      timeValue.textContent = formatTime(Number(timeRange.value));
    });
    timeApply.addEventListener("click", () => {
      settings.timeOfDay = Number(timeRange.value);
      const bakeMs = viewer.set_time_of_day(settings.timeOfDay);
      save(settings);
      status.textContent =
        bakeMs > 0 ? `Lighting applied · baked in ${bakeMs.toFixed(1)} ms` : "Lighting applied";
    });
  }
  debugToggle.addEventListener("click", () => {
    settings.debugLines = !settings.debugLines;
    viewer.set_debug_lines_visible(settings.debugLines);
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  fpsToggle.addEventListener("click", () => {
    settings.fpsCounter = !settings.fpsCounter;
    setFpsCounterVisible(settings.fpsCounter);
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  grassTextureToggle.addEventListener("click", () => {
    settings.grassTexture = !settings.grassTexture;
    viewer.set_grass_texture_enabled?.(settings.grassTexture);
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  grassShaderToggle.addEventListener("click", () => {
    settings.grassShader = !settings.grassShader;
    viewer.set_grass_shader_enabled?.(settings.grassShader);
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  grassDistance.addEventListener("input", () => {
    settings.grassDistance = Number(grassDistance.value);
    viewer.set_grass_distance?.(settings.grassDistance);
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  grassAmount.addEventListener("input", () => {
    settings.grassAmount = Number(grassAmount.value) / 100;
    viewer.set_grass_density?.(settings.grassAmount);
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  msaa.addEventListener("change", () => {
    settings.antiAliasing = msaa.value as AntiAliasing;
    actualMsaa = viewer.set_msaa_samples(requestedSamples(settings));
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  renderScaleSelect.addEventListener("change", () => {
    settings.renderScale = Number(renderScaleSelect.value) as RenderScale;
    apply();
    refresh();
    status.textContent = "Saved";
  });
  saturation.addEventListener("input", () => {
    settings.saturation = Number(saturation.value);
    applySaturation();
    save(settings);
    refresh();
    status.textContent = "Saved";
  });
  tyreEffects.addEventListener("change", () => {
    settings.tyreEffects = tyreEffects.value as TyreEffects;
    apply();
    refresh();
    status.textContent = "Saved";
  });
  resetButton.addEventListener("click", resetAll);
  closeButton.addEventListener("click", () => dialog.close());
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) {
      dialog.close();
    }
  });
  openButton.addEventListener("click", () => {
    refresh();
    status.textContent = "Changes apply live";
    dialog.showModal();
  });
  return controller;
}
