import {
  CAR_CATEGORIES,
  categoryFromQuery,
  findCarInCategory,
  loadSelectedCar,
  loadSelectedCategory,
  saveSelectedCategory,
} from "../src/ui/car-selection.ts";
import { findTrack, loadSelectedTrack } from "../src/ui/track-selection.ts";
import {
  driveRoomUrl,
  loadPlayerName,
  loadRelayUrl,
  lobbyInviteUrl,
  makeRoomCode,
  normalizeRaceLaps,
  normalizeRelayUrl,
  normalizeRoomCode,
  normalizeRoomMode,
  savePlayerName,
  saveRelayUrl,
  saveRoomPassword,
} from "../src/net/room.ts";
import {
  DEFAULT_RACE_LAPS,
  DEFAULT_ROOM_MODE,
  MAX_RACE_LAPS,
  MIN_RACE_LAPS,
  type RoomMode,
} from "../src/net/protocol.ts";

const params = new URLSearchParams(window.location.search);
const category = saveSelectedCategory(
  categoryFromQuery(window.location.search) ?? loadSelectedCategory(),
);
const selectedCar =
  findCarInCategory(params.get("car"), category) ?? loadSelectedCar(category);
const selectedTrack = findTrack(params.get("track")) ?? loadSelectedTrack();
const roomInput = document.querySelector<HTMLInputElement>("#room")!;
const nameInput = document.querySelector<HTMLInputElement>("#name")!;
const passwordInput = document.querySelector<HTMLInputElement>("#password")!;
const relayInput = document.querySelector<HTMLInputElement>("#relay")!;
const modeSelect = document.querySelector<HTMLSelectElement>("#mode")!;
const lapsField = document.querySelector<HTMLElement>("#laps-field")!;
const lapsSelect = document.querySelector<HTMLSelectElement>("#laps")!;
const carName = document.querySelector<HTMLElement>("#car-name")!;
const categoryName = document.querySelector<HTMLElement>("#category-name")!;
const trackName = document.querySelector<HTMLElement>("#track-name")!;
const modeName = document.querySelector<HTMLElement>("#mode-name")!;
const lapsName = document.querySelector<HTMLElement>("#laps-name")!;
const serverName = document.querySelector<HTMLElement>("#server-name")!;
const status = document.querySelector<HTMLElement>("#status")!;
const form = document.querySelector<HTMLFormElement>("#join-form")!;
const newRoomButton = document.querySelector<HTMLButtonElement>("#new-room")!;
const copyInviteButton = document.querySelector<HTMLButtonElement>("#copy-invite")!;

const categoryLabel =
  CAR_CATEGORIES.find((entry) => entry.id === category)?.name ?? category;
carName.textContent = selectedCar.name;
categoryName.textContent = categoryLabel;
trackName.textContent = selectedTrack.name;
relayInput.value = normalizeRelayUrl(params.get("ws")) ?? loadRelayUrl() ?? "";
if (params.get("ws")) {
  saveRelayUrl(relayInput.value);
}
roomInput.value = normalizeRoomCode(params.get("room")) ?? makeRoomCode();
nameInput.value = loadPlayerName();
modeSelect.value = params.has("mode")
  ? normalizeRoomMode(params.get("mode"))
  : DEFAULT_ROOM_MODE;
for (let laps = MIN_RACE_LAPS; laps <= MAX_RACE_LAPS; laps += 1) {
  const option = document.createElement("option");
  option.value = String(laps);
  option.textContent = `${laps} ${laps === 1 ? "lap" : "laps"}`;
  lapsSelect.append(option);
}
lapsSelect.value = String(
  params.has("laps")
    ? normalizeRaceLaps(params.get("laps"))
    : DEFAULT_RACE_LAPS,
);

function currentRelay(): string | null {
  return normalizeRelayUrl(relayInput.value, window.location.href);
}

function currentMode(): RoomMode {
  return normalizeRoomMode(modeSelect.value);
}

function currentLaps(): number {
  return normalizeRaceLaps(lapsSelect.value);
}

function updateLapsName(): void {
  const laps = currentLaps();
  lapsName.textContent = `${laps} ${laps === 1 ? "lap" : "laps"}`;
}

function updateModeUi(): void {
  const mode = currentMode();
  modeName.textContent = mode === "race" ? "Race" : "Free drive";
  const racing = mode === "race";
  lapsField.hidden = !racing;
  lapsSelect.disabled = !racing;
  lapsName.hidden = !racing;
}

function updateServerName(): void {
  const relay = currentRelay();
  serverName.textContent = relay
    ? `Server: ${new URL(relay).host}`
    : "Server: this page";
}

function currentRoom(): string {
  const room = normalizeRoomCode(roomInput.value);
  if (!room) {
    throw new Error("Room code must be 1–32 letters, numbers, - or _.");
  }
  return room;
}

function syncUrl(): void {
  try {
    const url = new URL(window.location.href);
    url.searchParams.set("room", currentRoom());
    url.searchParams.set("car", selectedCar.id);
    url.searchParams.set("track", selectedTrack.id);
    url.searchParams.set("category", category);
    url.searchParams.set("mode", currentMode());
    url.searchParams.set("laps", String(currentLaps()));
    const relay = currentRelay();
    if (relay) {
      url.searchParams.set("ws", relay);
    } else {
      url.searchParams.delete("ws");
    }
    window.history.replaceState(null, "", url);
  } catch {
    // Keep the editable field when the code is temporarily invalid.
  }
}

function setStatus(message: string, error = false): void {
  status.textContent = message;
  status.className = error ? "status error" : "status";
}

relayInput.addEventListener("input", () => {
  updateServerName();
  syncUrl();
});

roomInput.addEventListener("input", () => {
  const room = normalizeRoomCode(roomInput.value);
  if (room && room !== roomInput.value) {
    roomInput.value = room;
  }
  updateServerName();
  syncUrl();
});

newRoomButton.addEventListener("click", () => {
  roomInput.value = makeRoomCode();
  updateServerName();
syncUrl();
  roomInput.focus();
  roomInput.select();
  setStatus("New room code generated. Copy the invite link when ready.");
});

lapsSelect.addEventListener("change", () => {
  lapsSelect.value = String(currentLaps());
  updateLapsName();
  syncUrl();
});

modeSelect.addEventListener("change", () => {
  modeSelect.value = currentMode();
  updateModeUi();
  syncUrl();
});

copyInviteButton.addEventListener("click", async () => {
  try {
    const room = currentRoom();
    updateServerName();
syncUrl();
    const url = lobbyInviteUrl(
      window.location.href,
      room,
      selectedCar.id,
      selectedTrack.id,
      currentRelay(),
      category,
      currentLaps(),
      currentMode(),
    );
    saveRelayUrl(currentRelay());
    await navigator.clipboard.writeText(url);
    setStatus("Invite link copied.");
  } catch (error) {
    setStatus(error instanceof Error ? error.message : String(error), true);
  }
});

form.addEventListener("submit", (event) => {
  event.preventDefault();
  try {
    const room = currentRoom();
    const name = nameInput.value.trim();
    if (!name) {
      throw new Error("Enter a name.");
    }
    const password = passwordInput.value;
    savePlayerName(name);
    saveRoomPassword(password);
    saveRelayUrl(currentRelay());
    updateServerName();
syncUrl();
    const driveUrl = driveRoomUrl(
      new URL("../drive/", window.location.href).toString(),
      room,
      selectedCar.id,
      selectedTrack.id,
      currentRelay(),
      category,
      currentLaps(),
      currentMode(),
    );
    window.location.assign(driveUrl);
  } catch (error) {
    setStatus(error instanceof Error ? error.message : String(error), true);
  }
});

updateServerName();
updateModeUi();
updateLapsName();
syncUrl();
