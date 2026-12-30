import { BUILD_CHANNEL } from "../version.generated.ts";
import type { GamepadManager } from "../input/gamepad.ts";
import type { WheelFfb } from "../input/wheel-ffb.ts";
import {
  drivingInputStatusText,
  drivingInputStorageKey,
  loadDrivingInputPreference,
  sanitizeDrivingInputPreference,
  saveDrivingInputPreference,
  type DrivingInputPreference,
  type StorageLike,
} from "../input/driving-input.ts";

const STYLE_ID = "lapster-driving-input-style";

const STYLE = `
#assists-dialog .driving-input-controls {
  display: grid;
  gap: 10px;
  margin-bottom: 14px;
  padding-bottom: 12px;
  border-bottom: 1px solid #202630;
}
#assists-dialog .driving-input-header {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 6px 12px;
}
#assists-dialog .driving-input-controls h3 {
  margin: 4px 0 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: #cbd5e1;
}
#assists-dialog .driving-input-status {
  margin: 0;
  color: #8f9bab;
  font-size: 11px;
  overflow-wrap: anywhere;
}
#assists-dialog .driving-input-field {
  display: grid;
  gap: 4px;
  color: #8f9bab;
  font-size: 11px;
}
#assists-dialog .driving-input-field select {
  width: 100%;
  min-height: 30px;
  padding: 4px 8px;
  border: 1px solid #3a4350;
  border-radius: 4px;
  background: #151a21;
  color: #e6e8eb;
  font: inherit;
  font-size: 12px;
}
#assists-dialog .driving-input-note {
  margin: 0;
  color: #8f9bab;
  font-size: 11px;
}
`;

function ensureStyle(): void {
  if (document.querySelector(`#${STYLE_ID}`)) {
    return;
  }
  const style = document.createElement("style");
  style.id = STYLE_ID;
  style.textContent = STYLE;
  document.head.append(style);
}

export interface DrivingInputControlsOptions {
  wheel?: WheelFfb;
  gamepad?: GamepadManager;
  onChange?: (preference: DrivingInputPreference) => void;
  storage?: StorageLike | null;
  storageKey?: string;
}

export interface DrivingInputControlsController {
  refresh(): void;
  reset(): void;
  getPreference(): DrivingInputPreference;
}

export function setupDrivingInputControls(
  host: HTMLElement,
  options: DrivingInputControlsOptions = {},
): DrivingInputControlsController {
  ensureStyle();
  const storageKey =
    options.storageKey ?? drivingInputStorageKey(BUILD_CHANNEL === "dev");
  host.classList.add("driving-input-controls");
  host.innerHTML = `
    <div class="driving-input-header">
      <h3>Driving input</h3>
      <p id="driving-input-status" data-testid="driving-input-status" class="driving-input-status" aria-live="polite"></p>
    </div>
    <label class="driving-input-field">
      <span>Active driving source</span>
      <select id="driving-input" data-testid="driving-input" aria-label="Driving input">
        <option value="auto">Auto (Wheel → Gamepad → Keyboard)</option>
        <option value="wheel">Wheel</option>
        <option value="gamepad">Gamepad</option>
        <option value="keyboard">Keyboard</option>
      </select>
    </label>
    <p class="driving-input-note">Non-driving gamepad actions (Pause, Camera, Reset, Ready, menu) remain available.</p>`;

  const select = host.querySelector<HTMLSelectElement>("#driving-input")!;
  const status = host.querySelector<HTMLElement>("#driving-input-status")!;
  let preference = loadDrivingInputPreference(options.storage, storageKey);

  const availability = () => ({
    wheelHasSteering: options.wheel?.hasSteering === true,
    gamepadConnected: options.gamepad?.getState().connected === true,
  });

  const render = () => {
    select.value = preference;
    status.textContent = drivingInputStatusText(preference, availability());
  };

  const applyPreference = (next: DrivingInputPreference, notify: boolean) => {
    preference = sanitizeDrivingInputPreference(next);
    saveDrivingInputPreference(preference, options.storage, storageKey);
    render();
    if (notify) {
      options.onChange?.(preference);
    }
  };

  select.addEventListener("change", () => {
    applyPreference(select.value as DrivingInputPreference, true);
  });

  options.gamepad?.subscribe(() => {
    if (host.isConnected) {
      render();
    }
  });

  const dialog = host.closest("dialog");
  window.setInterval(() => {
    if (dialog?.open) {
      render();
    }
  }, 250);

  render();

  return {
    refresh: render,
    reset: () => applyPreference("auto", true),
    getPreference: () => preference,
  };
}
