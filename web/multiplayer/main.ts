import {
  CAR_CATEGORIES,
  carsInCategory,
  categoryFromQuery,
  findCarInCategory,
  loadSelectedCar,
  loadSelectedCategory,
  saveSelectedCar,
  saveSelectedCategory,
  type CarCategory,
} from "../src/ui/car-selection.ts";
import {
  findTrack,
  loadSelectedTrack,
  saveSelectedTrack,
  TRACK_OPTIONS,
} from "../src/ui/track-selection.ts";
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
let category: CarCategory = saveSelectedCategory(
  categoryFromQuery(window.location.search) ?? loadSelectedCategory(),
);
let selectedCar =
  findCarInCategory(params.get("car"), category) ?? loadSelectedCar(category);
let selectedTrack = findTrack(params.get("track")) ?? loadSelectedTrack();
let mode: RoomMode = params.has("mode")
  ? normalizeRoomMode(params.get("mode"))
  : DEFAULT_ROOM_MODE;
let laps = params.has("laps")
  ? normalizeRaceLaps(params.get("laps"))
  : DEFAULT_RACE_LAPS;

const roomInput = document.querySelector<HTMLInputElement>("#room")!;
const nameInput = document.querySelector<HTMLInputElement>("#name")!;
const passwordInput = document.querySelector<HTMLInputElement>("#password")!;
const relayInput = document.querySelector<HTMLInputElement>("#relay")!;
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
const customiseButton = document.querySelector<HTMLButtonElement>("#customise-session")!;

const dialog = document.querySelector<HTMLDialogElement>("#session-dialog")!;
const dialogForm = document.querySelector<HTMLFormElement>("#session-form")!;
const dialogMode = document.querySelector<HTMLSelectElement>("#session-mode")!;
const dialogLapsField = document.querySelector<HTMLElement>("#session-laps-field")!;
const dialogLaps = document.querySelector<HTMLSelectElement>("#session-laps")!;
const dialogCategory = document.querySelector<HTMLSelectElement>("#session-category")!;
const dialogCar = document.querySelector<HTMLSelectElement>("#session-car")!;
const dialogTrack = document.querySelector<HTMLSelectElement>("#session-track")!;
const dialogCancel = document.querySelector<HTMLButtonElement>("#session-cancel")!;

relayInput.value = normalizeRelayUrl(params.get("ws")) ?? loadRelayUrl() ?? "";
if (params.get("ws")) {
  saveRelayUrl(relayInput.value);
}
roomInput.value = normalizeRoomCode(params.get("room")) ?? makeRoomCode();
nameInput.value = loadPlayerName();

for (const entry of CAR_CATEGORIES) {
  const option = document.createElement("option");
  option.value = entry.id;
  option.textContent = entry.name;
  dialogCategory.append(option);
}
for (const track of TRACK_OPTIONS) {
  const option = document.createElement("option");
  option.value = track.id;
  option.textContent = track.name;
  dialogTrack.append(option);
}
for (let value = MIN_RACE_LAPS; value <= MAX_RACE_LAPS; value += 1) {
  const option = document.createElement("option");
  option.value = String(value);
  option.textContent = `${value} ${value === 1 ? "lap" : "laps"}`;
  dialogLaps.append(option);
}

function currentRelay(): string | null {
  return normalizeRelayUrl(relayInput.value, window.location.href);
}

function currentLaps(): number {
  return normalizeRaceLaps(laps);
}

function raceLapsForLinks(): number | null {
  return mode === "race" ? currentLaps() : null;
}

function updateServerName(): void {
  const relay = currentRelay();
  serverName.textContent = relay
    ? `Server: ${new URL(relay).host}`
    : "Server: this page";
}

function updateSummary(): void {
  const categoryLabel =
    CAR_CATEGORIES.find((entry) => entry.id === category)?.name ?? category;
  categoryName.textContent = categoryLabel;
  carName.textContent = selectedCar.name;
  trackName.textContent = selectedTrack.name;
  modeName.textContent = mode === "race" ? "Race" : "Free drive";
  lapsName.hidden = mode !== "race";
  lapsName.textContent = `${currentLaps()} ${
    currentLaps() === 1 ? "lap" : "laps"
  }`;
  updateServerName();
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
    url.searchParams.set("mode", mode);
    if (mode === "race") {
      url.searchParams.set("laps", String(currentLaps()));
    } else {
      url.searchParams.delete("laps");
    }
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

function refreshDialogCars(preferredId?: string): void {
  const nextCategory = dialogCategory.value as CarCategory;
  const options = carsInCategory(nextCategory);
  dialogCar.replaceChildren();
  for (const car of options) {
    const option = document.createElement("option");
    option.value = car.id;
    option.textContent = car.name;
    dialogCar.append(option);
  }
  if (preferredId && options.some((car) => car.id === preferredId)) {
    dialogCar.value = preferredId;
  } else if (options.length > 0) {
    dialogCar.value = options[0].id;
  }
}

function updateDialogLaps(): void {
  const racing = normalizeRoomMode(dialogMode.value) === "race";
  dialogLapsField.hidden = !racing;
  dialogLaps.disabled = !racing;
}

function openSessionDialog(): void {
  dialogMode.value = mode;
  dialogLaps.value = String(laps);
  dialogCategory.value = category;
  refreshDialogCars(selectedCar.id);
  dialogTrack.value = selectedTrack.id;
  updateDialogLaps();
  dialog.showModal();
  dialogMode.focus();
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
  syncUrl();
});

newRoomButton.addEventListener("click", () => {
  roomInput.value = makeRoomCode();
  syncUrl();
  roomInput.focus();
  roomInput.select();
  setStatus("New room code generated. Copy the invite link when ready.");
});

customiseButton.addEventListener("click", openSessionDialog);

dialogMode.addEventListener("change", updateDialogLaps);
dialogCategory.addEventListener("change", () => refreshDialogCars());
dialogCancel.addEventListener("click", () => dialog.close());

dialogForm.addEventListener("submit", (event) => {
  event.preventDefault();
  const nextMode = normalizeRoomMode(dialogMode.value);
  const nextCategory = saveSelectedCategory(dialogCategory.value as CarCategory);
  const nextCar = saveSelectedCar(dialogCar.value, nextCategory);
  const nextTrack = saveSelectedTrack(dialogTrack.value);
  category = nextCategory;
  selectedCar = nextCar;
  selectedTrack = nextTrack;
  mode = nextMode;
  laps = normalizeRaceLaps(dialogLaps.value);
  updateSummary();
  syncUrl();
  dialog.close();
  setStatus("Session settings saved.");
});

copyInviteButton.addEventListener("click", async () => {
  try {
    const room = currentRoom();
    syncUrl();
    const url = lobbyInviteUrl(
      window.location.href,
      room,
      selectedCar.id,
      selectedTrack.id,
      currentRelay(),
      category,
      raceLapsForLinks(),
      mode,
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
    syncUrl();
    const driveUrl = driveRoomUrl(
      new URL("../drive/", window.location.href).toString(),
      room,
      selectedCar.id,
      selectedTrack.id,
      currentRelay(),
      category,
      raceLapsForLinks(),
      mode,
    );
    window.location.assign(driveUrl);
  } catch (error) {
    setStatus(error instanceof Error ? error.message : String(error), true);
  }
});

updateSummary();
syncUrl();
