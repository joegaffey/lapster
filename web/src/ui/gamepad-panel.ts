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

function ensureStyle(): void {
  if (document.querySelector(`#${STYLE_ID}`)) {
    return;
  }
  const style = document.createElement("style");
  style.id = STYLE_ID;
  style.textContent = STYLE;
  document.head.append(style);
}

function deviceStatusText(state: GamepadDeviceState): string {
  if (!state.connected) {
    return "No gamepad connected";
  }
  const name = state.name || state.id || "Gamepad";
  return `Connected: ${name} · ${state.hasOverrides ? "custom bindings" : "auto"}`;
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
      <p id="gamepad-status" data-testid="gamepad-status" class="gamepad-status">No gamepad connected</p>
    </div>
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

  const render = (state: GamepadDeviceState) => {
    status.textContent = deviceStatusText(state);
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
