import {
  GAMEPAD_ACTIONS,
  GAMEPAD_ACTION_LABELS,
  formatGamepadBinding,
  type GamepadAction,
  type GamepadDeviceState,
  type GamepadManager,
} from "../input/gamepad.ts";

const STYLE_ID = "lapster-gamepad-controls-style";

const STYLE = `
#assists-dialog .gamepad-controls {
  display: grid;
  gap: 10px;
}
#assists-dialog .gamepad-controls + .wheel-controls {
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid #202630;
}
#assists-dialog .gamepad-header {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 6px 12px;
}
#assists-dialog .gamepad-controls h3 {
  margin: 4px 0 0;
  font-size: 11px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: #cbd5e1;
}
#assists-dialog .gamepad-status {
  margin: 0;
  color: #8f9bab;
  font-size: 11px;
  overflow-wrap: anywhere;
}
#assists-dialog .gamepad-device-field {
  display: grid;
  gap: 4px;
  color: #8f9bab;
  font-size: 11px;
}
#assists-dialog .gamepad-device-field select {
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
#assists-dialog .gamepad-device-hint {
  margin: 0;
  color: #fbbf24;
  font-size: 11px;
  overflow-wrap: anywhere;
}
#assists-dialog .gamepad-binding-list {
  display: grid;
  gap: 4px;
}
#assists-dialog .gamepad-binding-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  width: 100%;
  min-height: 30px;
  padding: 5px 8px;
  text-align: left;
}
#assists-dialog .gamepad-binding-row.is-capturing {
  border-color: #38bdf8;
  color: #38bdf8;
}
#assists-dialog .gamepad-binding-label {
  color: #cbd5e1;
}
#assists-dialog .gamepad-binding-value {
  color: #aeb8c6;
  text-align: right;
}
#assists-dialog .gamepad-binding-row.is-capturing .gamepad-binding-value {
  color: #38bdf8;
}
#assists-dialog .gamepad-footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}
`;

function escapeHtml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function ensureStyle(): void {
  if (document.querySelector(`#${STYLE_ID}`)) {
    return;
  }
  const style = document.createElement("style");
  style.id = STYLE_ID;
  style.textContent = STYLE;
  document.head.append(style);
}

function deviceOptionLabel(device: GamepadDeviceState["devices"][number]): string {
  const mapping = device.mapping.length > 0 ? device.mapping : "—";
  return `${device.id} · index ${device.index} · mapping: ${mapping}`;
}

function deviceStatusText(state: GamepadDeviceState): string {
  if (!state.connected) {
    return "No gamepad connected — connect one and press a button to wake it.";
  }
  const name = state.name || state.id || "Gamepad";
  const mode = state.hasOverrides ? "custom bindings" : "auto";
  const selection =
    state.selectedDeviceId !== null && state.selectedDeviceId === state.id
      ? " · manual device"
      : "";
  return `Connected: ${name} · ${mode}${selection}`;
}

export function setupGamepadControls(
  manager: GamepadManager,
  host: HTMLElement,
): void {
  ensureStyle();
  host.classList.add("gamepad-controls");
  host.innerHTML = `
    <div class="gamepad-header">
      <h3>Gamepad</h3>
      <p id="gamepad-status" data-testid="gamepad-status" class="gamepad-status">No gamepad connected — connect one and press a button to wake it.</p>
    </div>
    <label class="gamepad-device-field">
      <span>Device</span>
      <select id="gamepad-device" data-testid="gamepad-device" aria-label="Gamepad device">
        <option value="">Auto (prefer standard gamepad)</option>
      </select>
    </label>
    <p id="gamepad-device-hint" data-testid="gamepad-device-hint" class="gamepad-device-hint" hidden></p>
    <div class="gamepad-binding-list" role="group" aria-label="Gamepad bindings">
      ${GAMEPAD_ACTIONS.map(
        (action) => `
        <button
          type="button"
          class="gamepad-binding-row"
          id="gamepad-binding-${action}"
          data-testid="gamepad-binding-${action}"
          data-action="${action}"
        >
          <span class="gamepad-binding-label">${GAMEPAD_ACTION_LABELS[action]}</span>
          <span class="gamepad-binding-value"></span>
        </button>`,
      ).join("")}
    </div>
    <div class="gamepad-footer">
      <button id="gamepad-reset" data-testid="gamepad-reset" type="button">Reset gamepad to auto</button>
    </div>`;

  const status = host.querySelector<HTMLElement>("#gamepad-status")!;
  const deviceSelect = host.querySelector<HTMLSelectElement>("#gamepad-device")!;
  const deviceHint = host.querySelector<HTMLElement>("#gamepad-device-hint")!;
  const resetButton = host.querySelector<HTMLButtonElement>("#gamepad-reset")!;
  const rows = new Map<
    GamepadAction,
    { button: HTMLButtonElement; value: HTMLSpanElement }
  >();
  for (const action of GAMEPAD_ACTIONS) {
    const button = host.querySelector<HTMLButtonElement>(
      `#gamepad-binding-${action}`,
    )!;
    const value = button.querySelector<HTMLSpanElement>(
      ".gamepad-binding-value",
    )!;
    rows.set(action, { button, value });
    button.addEventListener("click", () => {
      manager.startCapture(action);
    });
  }

  resetButton.addEventListener("click", () => {
    manager.resetActiveToAuto();
  });

  let lastDeviceSignature = "";
  deviceSelect.addEventListener("change", () => {
    manager.selectDevice(deviceSelect.value || null);
  });

  const renderDevices = (state: GamepadDeviceState) => {
    const signature = JSON.stringify([
      state.selectedDeviceId,
      state.devices.map((device) => [
        device.id,
        device.index,
        device.mapping,
      ]),
    ]);
    if (signature !== lastDeviceSignature) {
      lastDeviceSignature = signature;
      const options = [
        '<option value="">Auto (prefer standard gamepad)</option>',
        ...state.devices.map((device) => {
          const value = escapeHtml(device.id);
          return `<option value="${value}">${escapeHtml(deviceOptionLabel(device))}</option>`;
        }),
      ];
      if (
        state.selectedDeviceId !== null &&
        !state.devices.some((device) => device.id === state.selectedDeviceId)
      ) {
        options.push(
          `<option value="${escapeHtml(state.selectedDeviceId)}">${escapeHtml(
            `${state.selectedDeviceId} · disconnected (remembered)`,
          )}</option>`,
        );
      }
      deviceSelect.innerHTML = options.join("");
    }
    const selectedValue = state.selectedDeviceId ?? "";
    const exists = Array.from(deviceSelect.options).some(
      (option) => option.value === selectedValue,
    );
    deviceSelect.value = exists ? selectedValue : "";
    deviceHint.hidden = state.devices.length <= 1;
    deviceHint.textContent =
      state.devices.length > 1
        ? "Multiple devices detected — choose your gamepad above/below"
        : "";
  };

  const render = (state: GamepadDeviceState) => {
    status.textContent = deviceStatusText(state);
    renderDevices(state);
    for (const action of GAMEPAD_ACTIONS) {
      const row = rows.get(action)!;
      const capturing = state.capture === action;
      row.button.classList.toggle("is-capturing", capturing);
      row.button.setAttribute(
        "aria-label",
        `${GAMEPAD_ACTION_LABELS[action]}: ${
          capturing
            ? "Press a button or move an axis…"
            : formatGamepadBinding(state.bindings[action])
        }`,
      );
      row.value.textContent = capturing
        ? "Press a button or move an axis…"
        : formatGamepadBinding(state.bindings[action]);
    }
  };

  manager.subscribe(render);
}
