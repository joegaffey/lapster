import init, { DriveViewer } from "../pkg/sim_render.js";
import { IndexedDbPackCache } from "../src/assets/cache.ts";
import {
  EDITOR_TRACK_ID,
  EDITOR_TRACK_CACHE_KEY,
  TRACK_ED_TRACK_ID,
  TRACK_ED_TRACK_CACHE_KEY,
} from "../src/assets/editor-track.ts";
import { loadPackFromBytes, loadPackFromUrl, withPackVersion } from "../src/assets/loader.ts";
import { setupHud } from "../src/ui/hud.ts";
import { setupMenu, type AppMenuController } from "../src/ui/menu.ts";
import { isRaceStateView, type RaceStateView } from "../src/contracts/race-state.ts";
import { RaceDirector, raceLayoutLength, type RaceView } from "../src/race/race-director.ts";
import {
  computeRaceStandings,
  standingsToResultRows,
} from "../src/race/race-standings.ts";
import {
  buildRaceResultRows,
  raceResultSignature,
  type RaceResultRow,
} from "../src/race/race-results.ts";
import { resolveSpectatorSlot } from "../src/race/spectator.ts";
import { APP_VERSION, BUILD_CHANNEL } from "../src/version.generated.ts";
import { checkForUpdate } from "../src/update.ts";
import { setupPwa } from "../src/pwa.ts";
import { setupTouchControls } from "../src/ui/touch.ts";
import { setupCarSetupDialog } from "../src/ui/car-setup.ts";
import { setupAssistsDialog } from "../src/ui/assists.ts";
import { cockpitRpmOffset } from "../src/ui/cockpit-offsets.ts";
import { setupDevMenu } from "../src/ui/dev-menu.ts";
import { recordFrame } from "../src/ui/fps.ts";
import { hideLoading, showLoading, showLoadingFailure } from "../src/ui/loading.ts";
import {
  CAR_OPTIONS,
  carsInCategory,
  categoryFromQuery,
  findCar,
  findCarInCategory,
  loadCarPaint,
  loadSelectedCar,
  loadSelectedCategory,
  saveSelectedBay,
  selectedBay,
} from "../src/ui/car-selection.ts";
import { selectAiRoster } from "../src/race/ai-roster.ts";
import { findTrack, loadSelectedTrack } from "../src/ui/track-selection.ts";
import { PhysicsClient, type PhysicsDiagnostics } from "../src/sim/physics.ts";
import {
  shouldPlayContactSound,
  type ContactEvent,
} from "../src/sim/contacts.ts";
import { PlayerStateBuffer } from "../src/sim/player-state.ts";
import { freezeAiWheels } from "../src/sim/ai-smoothing.ts";
import {
  aiRenderSource,
  resolveAiRenderFrame,
} from "../src/sim/ai-render.ts";
import {
  createAiDebugHistory,
  pushBounded,
  sampleRawAiFrame,
  sampleRenderedAiPose,
  type AiDebugHistory,
} from "../src/sim/ai-debug.ts";
import { initializeSab, validateSab } from "../src/sim/sab.ts";
import { SAB_TOTAL_SIZE } from "../src/types/asset-layout.ts";
import {
  NEAREST_SLOT,
  SampleEngineAudio as EngineSimAudio,
  SampleRemoteEngineAudio as RemoteEngineAudio,
  type RemoteAudioOptions,
  type RemoteEngineState,
} from "../src/audio/sample-engine-audio.ts";
import { revLimiterCue } from "../src/audio/rev-limiter.ts";
import {
  aiAudioFromVoices,
  clampAiVoices,
  loadAiVoices,
  parseAiAudioOverride,
  saveAiVoices,
  type AiAudioMode,
} from "../src/audio/ai-audio-setting.ts";
import { REMOTE_MAX_DISTANCE } from "../src/audio/remote-engine-mix.ts";
import { WheelFfb } from "../src/input/wheel-ffb.ts";
import { rateLimitSteering } from "../src/input/steering-rate.ts";
import {
  GamepadManager,
  gamepadStorageKey,
  type GamepadSample,
} from "../src/input/gamepad.ts";
import {
  drivingInputStorageKey,
  loadDrivingInputPreference,
  resolveDrivingInput,
  sanitizeDrivingInputPreference,
  type DrivingInputPreference,
  type DrivingInputSource,
} from "../src/input/driving-input.ts";
import { RelayClient } from "../src/net/relay.ts";
import {
  MULTIPLAYER_INTERPOLATION_MS,
  RemoteStateBuffer,
} from "../src/net/remote-state.ts";
import {
  buildRemoteProxyUpdate,
  parseContactDelay,
  parseContactMode,
  RemoteFreshness,
  type ContactMode,
  type RemoteProxyUpdate,
} from "../src/sim/remote-contact.ts";
import {
  loadPlayerName,
  loadRoomPassword,
  normalizeRaceLaps,
  normalizeRelayUrl,
  normalizeRoomCode,
  normalizeRoomMode,
  saveRelayUrl,
} from "../src/net/room.ts";
import type { PlayerInfo, StateMessage } from "../src/net/protocol.ts";
import type {
  RaceFinishedMessage,
  RacePhase,
  RaceProgressInfo,
  RaceProgressMessage,
  RaceQuitVoteMessage,
  RaceStartMessage,
} from "../src/net/protocol.ts";
import {
  canToggleReady,
  isRacingRemote,
  lobbyRows,
  nextReadyValue,
  racingPlayerCount,
} from "../src/net/race-lobby.ts";
import { SNAPSHOT_STATE } from "../src/types/asset-layout.ts";
import { versionedWasmUrl } from "../src/wasm-init.ts";

interface CockpitShot {
  eye: [number, number, number];
  target: [number, number, number];
  fovY: number;
}

interface DriveCockpitApi {
  beginCockpitCalibration: () => string;
  endCockpitCalibration: () => string;
  cockpitCamera: () => string;
  setCockpitCamera: (shot: unknown) => string;
  dialOffsets: () => string;
  setDialOffset: (source: string, x: number, y: number, z: number) => string;
  recenter: () => string;
}

declare global {
  interface Window {
    __driveViewerReady?: boolean;
    __driveViewerError?: string;
    __driveViewer?: DriveViewer;
    __driveCockpit?: DriveCockpitApi;
    __driveAudio?: EngineSimAudio;
    __remoteAudio?: RemoteEngineAudio;
    __wheelFfb?: WheelFfb;
    __relay?: RelayClient;
    __driveContactEvents?: number;
    __aiDebug?: AiDebugHistory;
    __driveRaceOverlay?: DriveRaceOverlayApi;
    __driveContactProxy?: DriveContactProxyApi;
  }
}

interface DriveRaceOverlayApi {
  showResults: () => boolean;
  finishAi: (slot: number) => boolean;
  finishPlayer: () => boolean;
  state: () => string;
}

/** Test-only hook, present only when the hidden `?contact` flag is set. */
interface DriveContactProxyApi {
  mode: ContactMode;
  push: (updates: RemoteProxyUpdate[]) => void;
  diagnostics: () => PhysicsDiagnostics | null;
}

const AUDIO_STORAGE_KEY =
  BUILD_CHANNEL === "dev" ? "lapster.audio.dev.v1" : "lapster.audio.v1";
setupHud();
let appMenuController: AppMenuController | null = null;
appMenuController = setupMenu({
  onOpen: () => {
    reconcileGamePause();
  },
  onClose: () => {
    if (pauseReconcileTimer !== null) {
      clearTimeout(pauseReconcileTimer);
    }
    pauseReconcileTimer = setTimeout(() => {
      pauseReconcileTimer = null;
      reconcileGamePause();
    }, 0);
  },
});
checkForUpdate();

const params = new URLSearchParams(window.location.search);
const devMode = params.has("dev") && params.get("dev") !== "0";
const aiDebug = params.get("aiDebug") === "1";
const overlayTestMode = params.get("overlayTest") === "1";
// Temporary `?aiNoWheels=1` diagnostic: freeze AI suspension travel and wheel
// steer/spin before rendering to isolate the AI-only visual stutter.
const aiNoWheels = params.get("aiNoWheels") === "1";
// Temporary AI stutter diagnostics: `?aiNoSmooth=1` skips the pose filter and
// `?aiRaw=1` skips the interpolation buffer and pose filter entirely.
const aiNoSmooth = params.get("aiNoSmooth") === "1";
const aiRaw = params.get("aiRaw") === "1";
// `?collisionDebug=1` draws per-car planar collision-box wireframes. Off by default.
const collisionDebug = params.get("collisionDebug") === "1";
const aiRenderMode = aiRenderSource(aiNoSmooth, aiRaw);
const DEV_TUNING_KEY = "lapster.tuning.dev.v1";
let storedDevTuning: string | null = null;
let storedTuning: any = null;
if (devMode) {
  try {
    storedDevTuning = localStorage.getItem(DEV_TUNING_KEY);
    storedTuning = storedDevTuning ? JSON.parse(storedDevTuning) : null;
    if (
      storedTuning?.camera &&
      (storedTuning.camera.cockpitGlassAlpha === 0.12 ||
        storedTuning.camera.cockpitGlassAlpha === 0.32)
    ) {
      storedTuning.camera.cockpitGlassAlpha = 0.06;
      storedDevTuning = JSON.stringify(storedTuning);
    }
  } catch {
    storedDevTuning = null;
    storedTuning = null;
  }
}
const trackParam = params.get("track");
const defaultTrack = findTrack(trackParam) ?? loadSelectedTrack();
const TRACK_URL = withPackVersion(
  trackParam && !findTrack(trackParam) ? trackParam : defaultTrack.url,
  APP_VERSION,
);
const carParam = params.get("car") || null;

function packUrlSegments(value: string): string[] {
  let path = value;
  try {
    path = new URL(value, "http://lapster.invalid/").pathname;
  } catch {
    path = value.split(/[?#]/, 1)[0];
  }
  return path.split("/").filter(Boolean);
}

function isPathSuffix(shorter: string[], longer: string[]): boolean {
  if (shorter.length === 0 || shorter.length > longer.length) {
    return false;
  }
  const offset = longer.length - shorter.length;
  return shorter.every((segment, index) => segment === longer[offset + index]);
}

function findCarByPackUrl(value: string) {
  const target = packUrlSegments(value);
  if (target.length === 0) {
    return null;
  }
  for (const car of CAR_OPTIONS) {
    const catalog = packUrlSegments(car.url);
    if (isPathSuffix(catalog, target) || isPathSuffix(target, catalog)) {
      return car;
    }
  }
  return null;
}

const catalogCarParam =
  findCar(carParam) ?? (carParam ? findCarByPackUrl(carParam) : null);
const queryCategory = categoryFromQuery(window.location.search);
const selectedCategory =
  queryCategory ?? catalogCarParam?.category ?? loadSelectedCategory();
const categoryCars = carsInCategory(selectedCategory);
const selectedCar = loadSelectedCar(selectedCategory);
const playerCar =
  catalogCarParam && catalogCarParam.category === selectedCategory
    ? catalogCarParam
    : findCarInCategory(carParam, selectedCategory) ?? selectedCar;
const customPackUrl =
  carParam !== null && !findCar(carParam) ? carParam : null;
const catalogCar =
  catalogCarParam && catalogCarParam.category === selectedCategory
    ? catalogCarParam
    : customPackUrl === null
      ? selectedCar
      : null;
const CAR_URL = withPackVersion(
  customPackUrl !== null &&
    (!catalogCarParam || catalogCarParam.category === selectedCategory)
    ? customPackUrl
    : playerCar.url,
  APP_VERSION,
);
const carBay = selectedBay(window.location.search, categoryCars.length);
const carPaint = resolveCarPaint();

function resolveCarPaint(): number | null {
  const raw = params.get("paint");
  if (raw !== null && raw.trim() !== "") {
    const value = Number(raw);
    if (Number.isFinite(value) && value >= 0) {
      return Math.trunc(value);
    }
  }
  return catalogCar ? loadCarPaint(catalogCar.id) : null;
}
const mpMode = params.get("mp") === "1";
const mpModeHint = normalizeRoomMode(params.get("mode"));
const soloMode = params.get("race") === "0";
const opponentsMode = params.get("opponents") === "same" ? "same" : "category";
const REMOTE_SLOTS = 3;
const AI_FIELD_MAX = 9;
// AI/opponent audio mode: 0 is off, 1 runs one EngineSim voice for the nearest
// AI, and 2..5 keeps that many per-slot EngineSim voices. `nearest`, `full`,
// `lite`, and `off` remain available as a `?aiAudio` diagnostic override.
const aiAudioOverride = parseAiAudioOverride(params);
// Effective setting for this session. A query override wins at load but is
// never persisted; moving the selector writes the stored value instead.
let aiVoiceSetting = aiAudioOverride?.voices ?? loadAiVoices();
let AI_AUDIO_MODE: AiAudioMode =
  aiAudioOverride?.mode ?? aiAudioFromVoices(aiVoiceSetting).mode;
let AI_AUDIO_VOICES =
  aiAudioOverride?.voices ?? aiAudioFromVoices(aiVoiceSetting).voices;
const DEFAULT_AI_COUNT = 3;
const DEFAULT_AI_PACE = 1;
const AI_PACE_INDICES: Record<string, number> = {
  chill: 0,
  club: 1,
  fast: 2,
};
const MULTIPLAYER_SEND_HZ = 30;
// Multiplayer contact defaults to `proxy`; the hidden `?contact=observe` flag
// is the rollback. One shorter remote timeline is shared by rendering and
// contact, with a hidden `?contactDelay=30|50|100` tuning override.
const contactMode = parseContactMode(params.get("contact"));
const mpInterpolationMs = parseContactDelay(
  params.get("contactDelay"),
  MULTIPLAYER_INTERPOLATION_MS,
);
const REMOTE_PROXY_SEND_HZ = 30;

function resolveAiCount(raceAvailable: boolean): number {
  if (mpMode || soloMode || !raceAvailable) {
    return 0;
  }
  const raw = params.get("ai");
  if (raw === null || raw.trim() === "") {
    return DEFAULT_AI_COUNT;
  }
  const value = Number(raw);
  if (!Number.isFinite(value)) {
    return DEFAULT_AI_COUNT;
  }
  return Math.min(AI_FIELD_MAX, Math.max(0, Math.trunc(value)));
}

function resolveAiPace(): number {
  const raw = params.get("aiPace");
  if (raw === null) {
    return DEFAULT_AI_PACE;
  }
  const value = AI_PACE_INDICES[raw];
  return typeof value === "number" ? value : DEFAULT_AI_PACE;
}

const DEFAULT_RACE_LAPS = 3;
const MIN_RACE_LAPS = 1;
const MAX_RACE_LAPS = 10;

function resolveRaceLaps(): number {
  const raw = params.get("laps");
  if (raw === null || raw.trim() === "") {
    return DEFAULT_RACE_LAPS;
  }
  const value = Number(raw);
  if (!Number.isFinite(value)) {
    return DEFAULT_RACE_LAPS;
  }
  const laps = Math.trunc(value);
  if (laps < MIN_RACE_LAPS || laps > MAX_RACE_LAPS) {
    return DEFAULT_RACE_LAPS;
  }
  return laps;
}

const canvas = document.querySelector<HTMLCanvasElement>("#view")!;
let renderScale = 1;
const status = document.querySelector<HTMLElement>("#status")!;
const asset = document.querySelector<HTMLElement>("#asset")!;
const speedLabel = document.querySelector<HTMLElement>("#speed")!;
const rpmLabel = document.querySelector<HTMLElement>("#rpm")!;
const gearLabel = document.querySelector<HTMLElement>("#gear")!;
const contactsLabel = document.querySelector<HTMLElement>("#contacts")!;
const rackTorqueLabel = document.querySelector<HTMLElement>("#rack-torque")!;
const surfaceLabel = document.querySelector<HTMLElement>("#surface")!;
const tickLabel = document.querySelector<HTMLElement>("#tick")!;
const stepP50Label = document.querySelector<HTMLElement>("#step-p50")!;
const stepP99Label = document.querySelector<HTMLElement>("#step-p99")!;
const fpsLabel = document.querySelector<HTMLElement>("#fps")!;
const wheelsLabel = document.querySelector<HTMLElement>("#wheels")!;
const resetButton = document.querySelector<HTMLButtonElement>("#reset")!;
const cameraButton = document.querySelector<HTMLButtonElement>("#camera-mode")!;
const bodyToggle = document.querySelector<HTMLButtonElement>("#body-toggle")!;
const audioButton = document.querySelector<HTMLButtonElement>("#audio-toggle")!;
const netBadge = document.querySelector<HTMLElement>("#net-badge")!;
const racePanel = document.querySelector<HTMLElement>("#race-panel")!;
const racePositionStat = document.querySelector<HTMLElement>("#race-position-stat")!;
const racePositionLabel = document.querySelector<HTMLElement>("#race-position")!;
const raceLapLabel = document.querySelector<HTMLElement>("#race-lap")!;
const raceSectorLabel = document.querySelector<HTMLElement>("#race-sector")!;
const raceCurrentLabel = document.querySelector<HTMLElement>("#race-current")!;
const raceLastLabel = document.querySelector<HTMLElement>("#race-last")!;
const raceBestLabel = document.querySelector<HTMLElement>("#race-best")!;
const raceWrongWayLabel = document.querySelector<HTMLElement>("#race-wrong-way")!;
const raceAiStat = document.querySelector<HTMLElement>("#race-ai-stat")!;
const raceAiValue = document.querySelector<HTMLElement>("#race-ai")!;
const raceQuitVoteButton = document.querySelector<HTMLButtonElement>("#race-quit-vote")!;
const raceQuitVotesLabel = document.querySelector<HTMLElement>("#race-quit-votes")!;
const raceCountdown = document.querySelector<HTMLElement>("#race-countdown")!;
const racePrerace = document.querySelector<HTMLElement>("#race-prerace")!;
const racePreraceMeta = document.querySelector<HTMLElement>("#race-prerace-meta")!;
const racePreraceField = document.querySelector<HTMLElement>("#race-prerace-field")!;
const raceReadyButton = document.querySelector<HTMLButtonElement>("#race-ready")!;
const raceResults = document.querySelector<HTMLElement>("#race-results")!;
const raceResultsRows = document.querySelector<HTMLElement>("#race-results-rows")!;
const raceRestartButton = document.querySelector<HTMLButtonElement>("#race-results-restart")!;
const raceOverlay = document.querySelector<HTMLCanvasElement>("#race-overlay")!;
const raceOverlayCtx = raceOverlay.getContext("2d", { willReadFrequently: true });

const CAMERA_STORAGE_KEY = BUILD_CHANNEL === "dev" ? "lapster.camera.dev.v1" : "lapster.camera.v1";
const DRIVING_INPUT_STORAGE_KEY = drivingInputStorageKey(BUILD_CHANNEL === "dev");
const keys = new Set<string>();
const wheelButtons = new Map<string, boolean>();
const GAMEPAD_MENU_BUTTONS = [
  "shiftUp",
  "gearUp",
  "shiftDown",
  "gearDown",
  "neutral",
  "reverse",
  "ready",
] as const;
const STOP_SPEED_MPS = 0.3;
let steer = 0;
let gear = 1;
let autoGears = true;
let autoClutch = true;
let shiftTimer = 0;
let wheelGearUntil = 0;
let queuedShift = 0;
let queuedNeutral = false;
let queuedReverse = false;
let heldNumberedGear = 0;
let lastSpeedMps = 0;
let previousForward = false;
let previousReverse = false;
let previousPadThrottle = 0;
let previousPadBrake = 0;
let previousWheelThrottle = 0;
type CameraMode = "chase" | "bonnet" | "cockpit" | "isometric";
let cameraMode: CameraMode = "chase";
let bodyVisible = true;
let lastFrame = performance.now() / 1000;
let frames = 0;
let accumulated = 0;
let physics: PhysicsClient | null = null;
let playerState: PlayerStateBuffer | null = null;
let physicsWorker = false;
let driveContactEvents = 0;
let lastPlayerPosition: [number, number, number] | null = null;
window.__driveContactEvents = driveContactEvents;
let relay: RelayClient | null = null;
let relaySeq = 1;
let relayUploadTimer: ReturnType<typeof setInterval> | null = null;
let lastRelayTick = -1;
let lastRemoteProxyFeedMs = 0;
const remotePlayers = new Map<number, RemotePlayer>();
const aiBuffers = new Map<number, RemoteStateBuffer>();
// AI-only render smoothing: one filtered pose per slot plus the last render
// time used to derive the filter delta. Never applied to the player or remote
// multiplayer cars.
const aiSmoothedFrames = new Map<number, Float32Array>();
// Temporary `?aiRaw=1` diagnostic: the most recent worker frame per slot,
// bounded to one frame per slot. Empty unless the flag is active.
const aiRawFrames = new Map<number, Float32Array>();
let aiLastRenderMs = 0;
const AI_INTERPOLATION_MS = 32;
let aiIgnoreFrames = false;
// Temporary `?aiDebug=1` capture of raw worker frames and rendered AI poses.
// Null (and effectively inert) unless the flag is set.
const aiDebugHistory: AiDebugHistory | null = aiDebug
  ? createAiDebugHistory()
  : null;
if (aiDebugHistory) {
  window.__aiDebug = aiDebugHistory;
}
let playerSteeringRate = 6;
let audio: EngineSimAudio | null = null;
let remoteAudio: RemoteEngineAudio | null = null;
let remoteSharesPlayerContext = false;
// Whether this session has AI or multiplayer opponents to voice.
let sessionHasOpponents = false;
// Player car audio profile, reused when rebuilding remote voices.
let playerAudioProfile: { engine?: string; vehicle?: string; car?: string } | undefined;
// AI slot (1..9) -> catalog engine/vehicle/car profile for positional voices.
const aiAudioProfiles = new Map<number, { engine: string; vehicle: string; car: string }>();
// Roster snapshot used to assign per-slot profiles when remote audio is rebuilt.
let sessionAiRoster: Array<{ id: string; engine: string; vehicle: string }> = [];
let wheel: WheelFfb | null = null;
let ffbSab: SharedArrayBuffer | null = null;
let gamepadManager: GamepadManager | null = null;
let drivingInputPreference: DrivingInputPreference = loadDrivingInputPreference(
  undefined,
  DRIVING_INPUT_STORAGE_KEY,
);
let activeDrivingSource: DrivingInputSource = "keyboard";
const storedAudioPreference = loadAudioPreference();
let audioEnabled = storedAudioPreference.enabled;
let audioMuted = storedAudioPreference.muted;
let audioGestureCleanup: (() => void) | null = null;
// Dedicated start-light beeper. It owns its own tiny AudioContext so the
// engine/remote voices are untouched.
let startBeepAudioContext: AudioContext | null = null;
let lastRpm = 900;
let redlineRpm = 8_000;
let raceSectorCount = 0;
let raceDirector: RaceDirector | null = null;
let localRace = false;
let playerGridSlot = 0;
let raceLaps = DEFAULT_RACE_LAPS;
let raceGeneration = 0;
// Generation of an in-flight local-race re-grid. While it matches the current
// raceGeneration, stale worker frames from the previous race are ignored so a
// finished race cannot reopen the results during the async pause/placement.
let racePreparingGeneration: number | null = null;
let inputLocked = false;
// `?spectate=1..9` follows an AI car with a locked, neutral player input.
let spectatorMode = false;
interface CountdownTimer {
  id: ReturnType<typeof setTimeout> | null;
  callback: () => void;
  remainingMs: number;
  startedAtMs: number;
  paused: boolean;
  done: boolean;
}
let countdownTimers: CountdownTimer[] = [];
let gamePaused = false;
let pauseReconcileTimer: ReturnType<typeof setTimeout> | null = null;
let workerRaceHold = false;
let workerPauseApplied = false;
let workerPauseChain: Promise<void> = Promise.resolve();
let resultsShown = false;
let resultsSignature = "";
let preraceShown = false;
// Multiplayer race lifecycle mirrored from the relay.
let mpPhase: RacePhase = "lobby";
let mpFreeDrive = mpMode && mpModeHint !== "race";
let mpRaceId = 0;
let mpRaceLocked = false;
let mpSpectating = false;
let mpLocalFinished = false;
let mpLocalFinishTime: number | null = null;
let mpLocalStartMs: number | null = null;
let mpFinalProgressSent = false;
let mpProgressLastSentMs = 0;
let mpQuitVoted = false;
let mpQuitVotes = 0;
let mpQuitTotal = 0;
const mpProgress = new Map<number, RaceProgressInfo>();
const mpGridOffsets = new Map<number, number>();
let mpLayoutLength = 0;
let mpSpectatorTimer: ReturnType<typeof setInterval> | null = null;
let mpSpectatorCursor = 0;
const MP_PROGRESS_INTERVAL_MS = 250;

type RaceOverlayCountdownStep = "1" | "2" | "3" | "4" | "5" | "GO";

type RaceOverlayContent =
  | { kind: "none" }
  | { kind: "countdown"; step: RaceOverlayCountdownStep }
  | { kind: "results"; rows: RaceResultRow[] };

interface XrOverlayApi {
  set_xr_overlay_texture?: (
    width: number,
    height: number,
    rgba: Uint8Array,
  ) => void;
  set_xr_overlay_visible?: (visible: boolean) => void;
  set_xr_overlay_anchor?: (
    x: number,
    y: number,
    z: number,
    width: number,
    height: number,
  ) => void;
}

let raceOverlayContent: RaceOverlayContent = { kind: "none" };
let lastRaceOverlayKey = "none";
let gearRatios: number[] = [3.48, 2.02, 1.39, 1.0, 0.72, 0.6];
let maxGear = gearRatios.length;
let autoShiftCooldown = 0;
let previousAutoThrottle = 0;
let workerAssists = {
  tc: true,
  tcStrength: 0.5,
  abs: true,
  esc: true,
  escStrength: 0.5,
  steeringSensitivity: 1,
};

interface RemotePlayer {
  id: number;
  name: string;
  rig: number;
  spectating: boolean;
  buffer: RemoteStateBuffer;
  freshness: RemoteFreshness;
}

async function loadPack(url: string) {
  try {
    return await loadPackFromUrl(url, new IndexedDbPackCache());
  } catch {
    return await loadPackFromUrl(url);
  }
}

async function loadLocalTrackPack(
  key: string,
  label: string,
  help: string,
) {
  const bytes = await new IndexedDbPackCache().get(key);
  if (!bytes) {
    throw new Error(`No ${label} track found. ${help}`);
  }
  try {
    return await loadPackFromBytes(bytes);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    throw new Error(`${label} track is invalid: ${message}`);
  }
}

async function loadEditorTrackPack() {
  return loadLocalTrackPack(
    EDITOR_TRACK_CACHE_KEY,
    "editor",
    "Open the track editor and choose Test drive first.",
  );
}

async function loadTrackEdPack() {
  return loadLocalTrackPack(
    TRACK_ED_TRACK_CACHE_KEY,
    "track-ed",
    "Open track-ed and choose Test drive first.",
  );
}

function resizeCanvas() {
  const ratio = Math.min(window.devicePixelRatio || 1, 2) * renderScale;
  const width = Math.max(1, Math.floor(canvas.clientWidth * ratio));
  const height = Math.max(1, Math.floor(canvas.clientHeight * ratio));
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    return true;
  }
  return false;
}

function formatRaceTime(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) {
    return "—";
  }
  if (!Number.isFinite(seconds) || seconds < 0) {
    return "—";
  }
  const minutes = Math.floor(seconds / 60);
  const remainder = seconds - minutes * 60;
  return `${minutes}:${remainder.toFixed(2).padStart(5, "0")}`;
}

function updateRaceHud(telemetry: any) {
  if (soloMode) {
    racePanel.hidden = true;
    return;
  }
  if (mpMode) {
    updateMultiplayerRaceHud(telemetry);
    return;
  }
  const race = telemetry?.raceState;
  if (!isRaceStateView(race) || !race.available) {
    racePanel.hidden = true;
    return;
  }
  racePanel.hidden = false;
  if (raceDirector) {
    if (racePreparingGeneration === raceGeneration) {
      // The worker still reports the previous (possibly finished) race while
      // it is being paused and re-gridded. Ignore those frames so results stay
      // hidden and the pre-race gate can appear once placement completes.
      raceResults.hidden = true;
    } else {
      raceDirector.updatePlayer(race);
      const view = raceDirector.view();
      const displayLap = Math.min(Math.max(1, race.lap), view.totalLaps);
      raceLapLabel.textContent = `${displayLap}/${view.totalLaps}`;
      racePositionStat.hidden = false;
      racePositionLabel.textContent = `P${view.playerPosition}/${view.cars.length}`;
      if (view.playerFinished && !resultsShown) {
        showRaceResults(view);
      } else if (resultsShown) {
        // AI cars can finish after the player. Keep the visible rows in sync
        // without rebuilding the DOM (or re-uploading the XR texture) every
        // frame; a result row only changes when a time, position, or lap does.
        const rows = buildRaceResultRows(view);
        if (raceResultSignature(rows) !== resultsSignature) {
          showResultRows(rows);
        }
      }
    }
  } else {
    raceLapLabel.textContent = String(race.lap);
    racePositionStat.hidden = true;
  }
  raceSectorLabel.textContent =
    raceSectorCount > 0
      ? `S${race.sector}/${raceSectorCount}`
      : `S${race.sector}`;
  raceCurrentLabel.textContent = formatRaceTime(race.current_lap_time);
  raceLastLabel.textContent = formatRaceTime(race.last_lap_time);
  raceBestLabel.textContent = formatRaceTime(race.best_lap_time);
  raceWrongWayLabel.hidden = !race.wrong_way;
  const aiCount =
    typeof telemetry?.aiCount === "number" && Number.isFinite(telemetry.aiCount)
      ? Math.max(0, Math.trunc(telemetry.aiCount))
      : 0;
  raceAiStat.hidden = aiCount <= 0;
  raceAiValue.textContent = String(aiCount);
}

function updateMultiplayerRaceHud(telemetry: any): void {
  if (mpFreeDrive) {
    racePanel.hidden = true;
    raceQuitVoteButton.hidden = true;
    raceQuitVotesLabel.hidden = true;
    return;
  }
  const race = telemetry?.raceState;
  const standings = multiplayerStandings();
  const self = standings.find((car) => car.isPlayer);
  racePanel.hidden = false;
  if (self) {
    racePositionStat.hidden = false;
    racePositionLabel.textContent = `P${self.position}/${standings.length}`;
  } else {
    racePositionStat.hidden = true;
  }
  raceAiStat.hidden = true;
  if (isRaceStateView(race) && race.available) {
    const displayLap = Math.min(Math.max(1, race.lap), raceLaps);
    raceLapLabel.textContent = `${displayLap}/${raceLaps}`;
    raceSectorLabel.textContent =
      raceSectorCount > 0
        ? `S${race.sector}/${raceSectorCount}`
        : `S${race.sector}`;
    raceCurrentLabel.textContent = formatRaceTime(race.current_lap_time);
    raceLastLabel.textContent = formatRaceTime(race.last_lap_time);
    raceBestLabel.textContent = formatRaceTime(race.best_lap_time);
    raceWrongWayLabel.hidden = !race.wrong_way;
  } else {
    raceLapLabel.textContent = `${Math.max(1, self?.lap ?? 1)}/${raceLaps}`;
    raceWrongWayLabel.hidden = true;
  }
  updateQuitVoteUi();
}

function updateHud(telemetry: any) {
  speedLabel.textContent = telemetry.speedKph.toFixed(1);
  rpmLabel.textContent = String(Math.round(telemetry.rpm));
  gearLabel.textContent =
    telemetry.gear < 0
      ? "R"
      : telemetry.gear === 0
        ? "N"
        : autoGears
          ? `A${telemetry.gear}`
          : `${telemetry.gear}`;
  contactsLabel.textContent = `${telemetry.contacts}/4`;
  rackTorqueLabel.textContent = `${telemetry.steeringRackTorque.toFixed(1)} Nm`;
  const surfaces = Array.from(
    new Set(
      telemetry.wheels
        .filter((wheel: any) => wheel.contact && wheel.surface)
        .map((wheel: any) => wheel.surface as string),
    ),
  );
  const road = audio?.roadState();
  surfaceLabel.textContent = surfaces.length
    ? `${surfaces.join(" / ")} · ${road ? road.gain.toFixed(3) : "no audio"}`
    : `air · ${road ? road.gain.toFixed(3) : "no audio"}`;
  tickLabel.textContent = String(telemetry.tick);
  stepP50Label.textContent = `${telemetry.stepP50Ms.toFixed(3)} ms`;
  stepP99Label.textContent = `${telemetry.stepP99Ms.toFixed(3)} ms`;

  wheelsLabel.replaceChildren();
  for (const wheel of telemetry.wheels) {
    const item = document.createElement("li");
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = `${wheel.name}${wheel.contact ? "" : " air"}`;
    const detail = document.createElement("span");
    detail.className = "muted";
    detail.textContent = `${Math.round(wheel.load)} N  slip ${wheel.slipRatio.toFixed(
      2,
    )}  μ ${wheel.surfaceFriction.toFixed(2)}`;
    item.append(name, detail);
    wheelsLabel.append(item);
  }
  updateRaceHud(telemetry);
  if (mpMode) {
    sendMpRaceProgress(telemetry?.raceState, performance.now());
  }
}

function setBodyVisible(visible: boolean) {
  bodyVisible = visible;
  window.__driveViewer?.set_body_visible(visible);
  bodyToggle.textContent = visible ? "Body: Visible" : "Body: Hidden";
}

function isCameraMode(value: string | null): value is CameraMode {
  return value === "chase" || value === "bonnet" || value === "cockpit" || value === "isometric";
}

function loadCameraMode(): CameraMode {
  try {
    const stored = localStorage.getItem(CAMERA_STORAGE_KEY);
    return isCameraMode(stored) ? stored : "chase";
  } catch {
    return "chase";
  }
}

function saveCameraMode(mode: CameraMode): void {
  try {
    localStorage.setItem(CAMERA_STORAGE_KEY, mode);
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

function setCameraMode(mode: CameraMode) {
  cameraMode = mode;
  window.__driveViewer?.set_camera_mode(mode);
  saveCameraMode(mode);
  cameraButton.textContent =
    mode === "isometric"
      ? "Camera: Isometric"
      : mode === "cockpit"
        ? "Camera: Cockpit"
        : mode === "bonnet"
          ? "Camera: Bonnet"
          : "Camera: Chase";
  if (mode === "chase" || mode === "isometric") {
    setBodyVisible(true);
  }
  if (gamePaused || appMenuController?.isOpen()) {
    try {
      // The flat loop skips rendering while the menu pauses the race, so draw
      // one frame now to show the new camera immediately behind the dialog.
      window.__driveViewer?.render_current?.();
    } catch (error) {
      console.warn("camera preview render failed", error);
    }
  }
}

function toggleCameraMode() {
  setCameraMode(
    cameraMode === "chase"
      ? "bonnet"
      : cameraMode === "bonnet"
        ? "cockpit"
        : cameraMode === "cockpit"
          ? "isometric"
          : "chase",
  );
}

// T3d: per-car cockpit calibration. The console helpers write this key so the
// chosen eye/target survives reloads without any menu UI. Mazda RX-7 first; the
// key always uses the car pack id returned by the viewer.
const COCKPIT_STORAGE_PREFIX = "lapster.cockpit.v1.";
const COCKPIT_FIRST_CAR_ID = "mazda-rx7";

function cockpitStorageKey(carId: string): string {
  return `${COCKPIT_STORAGE_PREFIX}${carId}`;
}

function finiteTriple(value: unknown): [number, number, number] | null {
  if (!Array.isArray(value) || value.length < 3) {
    return null;
  }
  const triple = [Number(value[0]), Number(value[1]), Number(value[2])];
  return triple.every((item) => Number.isFinite(item))
    ? (triple as [number, number, number])
    : null;
}

function parseCockpitShot(value: unknown): CockpitShot | null {
  if (!value || typeof value !== "object") {
    return null;
  }
  const record = value as Record<string, unknown>;
  const eye = finiteTriple(record.eye);
  const target = finiteTriple(record.target);
  const fovY = Number(record.fovY);
  if (!eye || !target || !Number.isFinite(fovY)) {
    return null;
  }
  return { eye, target, fovY };
}

function loadCockpitShot(carId: string): CockpitShot | null {
  try {
    const raw = localStorage.getItem(cockpitStorageKey(carId));
    return raw ? parseCockpitShot(JSON.parse(raw)) : null;
  } catch {
    return null;
  }
}

function saveCockpitShot(carId: string, shot: CockpitShot): void {
  try {
    localStorage.setItem(cockpitStorageKey(carId), JSON.stringify(shot));
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

function applyCockpitShot(target: DriveViewer, shot: CockpitShot): boolean {
  try {
    target.set_cockpit_camera(shot.eye, shot.target, shot.fovY);
    return true;
  } catch (error) {
    console.warn("cockpit camera update failed", error);
    return false;
  }
}

function sub3(a: ArrayLike<number>, b: ArrayLike<number>): number[] {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function cross3(a: ArrayLike<number>, b: ArrayLike<number>): number[] {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

function normalize3(value: ArrayLike<number>): number[] {
  const length = Math.hypot(value[0], value[1], value[2]) || 1;
  return [value[0] / length, value[1] / length, value[2] / length];
}

function mat4Multiply(a: ArrayLike<number>, b: ArrayLike<number>): Float32Array {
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

// Rigid scene-world -> XR local-floor transform with the cockpit eye at the
// local-floor origin and the car's forward on local -Z. Per-eye XR view
// matrices multiply by this so the headset pose is the cockpit camera.
function cockpitWorldToLocal(reference: any): Float32Array {
  const world = reference?.world ?? {};
  const eye = (world.eye ?? [0, 0, 0]) as ArrayLike<number>;
  const target = (world.target ?? [0, 0, -1]) as ArrayLike<number>;
  const upIn = (world.up ?? [0, 1, 0]) as ArrayLike<number>;
  const forward = normalize3(sub3(target, eye));
  const right = normalize3(cross3(forward, upIn));
  const up = cross3(right, forward);
  const back = [-forward[0], -forward[1], -forward[2]];
  const tx = -(right[0] * eye[0] + right[1] * eye[1] + right[2] * eye[2]);
  const ty = -(up[0] * eye[0] + up[1] * eye[1] + up[2] * eye[2]);
  const tz = -(back[0] * eye[0] + back[1] * eye[1] + back[2] * eye[2]);
  return new Float32Array([
    right[0], up[0], back[0], 0,
    right[1], up[1], back[1], 0,
    right[2], up[2], back[2], 0,
    tx, ty, tz, 1,
  ]);
}

function setNetBadge(message: string, error = false): void {
  netBadge.hidden = !mpMode;
  netBadge.textContent = message;
  netBadge.classList.toggle("error", error);
}

function removeRemotePlayer(playerId: number): void {
  const remote = remotePlayers.get(playerId);
  if (!remote) {
    return;
  }
  remotePlayers.delete(playerId);
  remoteAudio?.remove(remote.rig);
  const ghostApi = window.__driveViewer as
    | (DriveViewer & { set_remote_ghost?: (slot: number, ghost: boolean) => void })
    | undefined;
  ghostApi?.set_remote_ghost?.(remote.rig, false);
  window.__driveViewer?.set_remote_visible(remote.rig, false);
  // The worker's proxy list is replaced by the feed. Clear it explicitly when
  // the last remote leaves, otherwise the feed stops running entirely.
  if (remotePlayers.size === 0) {
    physics?.updateRemoteProxies([]);
  }
}

function syncRemoteRoster(players: PlayerInfo[]): void {
  if (!relay) {
    return;
  }
  const ids = new Set(players.map((player) => player.id));
  for (const playerId of [...remotePlayers.keys()]) {
    if (playerId === relay.playerId || !ids.has(playerId)) {
      removeRemotePlayer(playerId);
    }
  }
  for (const player of players) {
    if (player.id === relay.playerId) {
      continue;
    }
    const existing = remotePlayers.get(player.id);
    if (existing) {
      existing.name = player.name;
      existing.spectating = player.spectating;
      continue;
    }
    if (player.slot < 0 || player.slot > REMOTE_SLOTS) {
      continue;
    }
    remotePlayers.set(player.id, {
      id: player.id,
      name: player.name,
      rig: player.slot,
      spectating: player.spectating,
      buffer: new RemoteStateBuffer(mpInterpolationMs),
      freshness: new RemoteFreshness(),
    });
  }
  if (mpMode) {
    if (mpFreeDrive) {
      mpSpectating = false;
      if (mpSpectatorTimer !== null) {
        stopMpSpectatorCamera();
      }
      updateQuitVoteUi();
    } else {
      const self = players.find((player) => player.id === relay.playerId);
      if (self) {
        const wasSpectating = mpSpectating;
        mpSpectating = self.spectating;
        if (mpSpectating) {
          inputLocked = true;
          startMpSpectatorCamera();
        } else if (wasSpectating) {
          stopMpSpectatorCamera();
        }
        if (preraceShown) {
          showMultiplayerPreRace();
        }
      }
      if (!mpSpectating && mpSpectatorTimer !== null) {
        stopMpSpectatorCamera();
      }
      updateQuitVoteUi();
    }
  }
  setNetBadge(
    `Room ${relay.room} · ${players.length}/${relay.maxPlayers} · linked`,
  );
}

function handleRelayState(message: StateMessage): void {
  if (!relay || message.player_id === relay.playerId) {
    return;
  }
  const remote = remotePlayers.get(message.player_id);
  if (!isRacingRemote(remote)) {
    return;
  }
  remote.buffer.push(message.seq, message.tick, message.state, performance.now());
}

function frameToRemoteState(frame: Float32Array): RemoteEngineState {
  return {
    rpm: frame[SNAPSHOT_STATE.engineRpm],
    speedMps: Math.hypot(
      frame[SNAPSHOT_STATE.velocity],
      frame[SNAPSHOT_STATE.velocity + 2],
    ),
    gear: Math.round(frame[SNAPSHOT_STATE.gear]),
    throttle: frame[SNAPSHOT_STATE.throttle],
    brake: frame[SNAPSHOT_STATE.brake],
    wheels: Array.from({ length: 4 }, (_, wheel) => ({
      slipRatio: frame[SNAPSHOT_STATE.slipRatio + wheel],
      slipAngle: frame[SNAPSHOT_STATE.slipAngle + wheel],
      load: frame[SNAPSHOT_STATE.tireLoad + wheel],
      contact: frame[SNAPSHOT_STATE.contactFlags + wheel] > 0.5,
    })),
  };
}

function renderRemotePlayers(
  now: number,
  localState: Float32Array,
  deltaSeconds: number,
): void {
  const viewer = window.__driveViewer;
  if (!viewer) {
    return;
  }
  const ghostApi = viewer as DriveViewer & {
    set_remote_ghost?: (slot: number, ghost: boolean) => void;
  };
  const localX = localState[SNAPSHOT_STATE.position];
  const localZ = localState[SNAPSHOT_STATE.position + 2];
  for (const remote of remotePlayers.values()) {
    if (!isRacingRemote(remote)) {
      // A spectator's snapshot must never appear as a car or make sound.
      remoteAudio?.silence(remote.rig);
      viewer.set_remote_visible(remote.rig, false);
      continue;
    }
    const fresh = remote.freshness.update(remote.buffer.age(now), now);
    const frame = remote.buffer.frame(now);
    if (frame) {
      try {
        viewer.set_remote_state(remote.rig, frame);
        // Stale streams stay visible as a translucent ghost but cannot be felt
        // until 500 ms of fresh data restores the solid car.
        ghostApi.set_remote_ghost?.(remote.rig, !fresh);
      } catch (error) {
        console.warn("remote car update failed", error);
      }
      const dx = frame[SNAPSHOT_STATE.position] - localX;
      const dz = frame[SNAPSHOT_STATE.position + 2] - localZ;
      remoteAudio?.update(
        remote.rig,
        frameToRemoteState(frame),
        Math.hypot(dx, dz),
        deltaSeconds,
      );
    } else if (remote.buffer.age(now) > 2000) {
      remoteAudio?.silence(remote.rig);
      viewer.set_remote_visible(remote.rig, false);
    }
  }
  feedRemoteProxies(now);
}

/**
 * Sends the currently rendered remote poses to the worker at 30 Hz.
 *
 * `observe` sends nothing, so the worker stays inert. A fresh flag is included
 * per proxy: the worker stops colliding with it immediately, and also ages a
 * feed that stops without a final update.
 */
function feedRemoteProxies(now: number): void {
  if (!physics || contactMode !== "proxy" || remotePlayers.size === 0) {
    return;
  }
  if (now - lastRemoteProxyFeedMs < 1000 / REMOTE_PROXY_SEND_HZ) {
    return;
  }
  lastRemoteProxyFeedMs = now;
  const updates: RemoteProxyUpdate[] = [];
  for (const remote of remotePlayers.values()) {
    if (!isRacingRemote(remote)) {
      continue;
    }
    const frame = remote.buffer.frame(now);
    const update = buildRemoteProxyUpdate(
      remote.rig,
      frame,
      remote.freshness.isFresh,
    );
    if (update) {
      updates.push(update);
    }
  }
  physics.updateRemoteProxies(updates);
}

function resetMpRaceProgress(): void {
  mpProgress.clear();
  mpGridOffsets.clear();
  mpLocalFinished = false;
  mpLocalFinishTime = null;
  mpLocalStartMs = null;
  mpFinalProgressSent = false;
  mpProgressLastSentMs = 0;
  mpQuitVoted = false;
  mpQuitVotes = 0;
  mpQuitTotal = 0;
}

/**
 * Remembers a player's first pre-start distance so shared standings can apply
 * the same behind-the-line grid offset as `RaceDirector`.
 */
function recordMpGridOffset(progress: RaceProgressInfo): void {
  if (progress.started || mpGridOffsets.has(progress.player_id)) {
    return;
  }
  mpGridOffsets.set(
    progress.player_id,
    Math.max(0, Number.isFinite(progress.distance_m) ? progress.distance_m : 0),
  );
}

/**
 * Sends the local car's race progress at ~4 Hz while the room race is active.
 * A finished car sends one final update. Spectators never report progress.
 */
function sendMpRaceProgress(raceState: unknown, nowMs: number): void {
  if (!mpMode || mpFreeDrive || !relay || mpSpectating) {
    return;
  }
  if (mpPhase !== "countdown" && mpPhase !== "running") {
    return;
  }
  if (!isRaceStateView(raceState) || !raceState.available) {
    return;
  }
  if (!mpLocalFinished && raceState.started && raceState.lap > raceLaps) {
    mpLocalFinished = true;
    mpLocalFinishTime =
      mpLocalStartMs !== null
        ? Math.max(0, (nowMs - mpLocalStartMs) / 1000)
        : Math.max(0, raceState.current_lap_time);
  }
  const finished = mpLocalFinished;
  if (finished) {
    if (mpFinalProgressSent) {
      return;
    }
    mpFinalProgressSent = true;
  } else if (nowMs - mpProgressLastSentMs < MP_PROGRESS_INTERVAL_MS) {
    return;
  }
  mpProgressLastSentMs = nowMs;
  const info: RaceProgressInfo = {
    player_id: relay.playerId,
    lap: Math.max(1, raceState.lap),
    sector: Math.max(1, raceState.sector),
    progress: Math.min(1, Math.max(0, raceState.progress)),
    distance_m: Math.max(0, raceState.distance_m),
    started: raceState.started,
    finished,
    finish_time: finished ? mpLocalFinishTime : null,
    best_lap_time: raceState.best_lap_time,
  };
  relay.sendRaceProgress(mpRaceId, info);
  recordMpGridOffset(info);
  mpProgress.set(relay.playerId, info);
}

function racingRemoteRigs(): number[] {
  return [...remotePlayers.values()]
    .filter((remote) => !remote.spectating)
    .map((remote) => remote.rig)
    .sort((a, b) => a - b);
}

function applyMpSpectatorSlot(): void {
  const viewer = window.__driveViewer;
  const rigs = racingRemoteRigs();
  if (!viewer || rigs.length === 0) {
    return;
  }
  const slot = rigs[mpSpectatorCursor % rigs.length];
  viewer.set_spectator_slot(slot);
  setBodyVisible(false);
}

/** Cycles the spectator camera across racing players' remote rigs. */
function startMpSpectatorCamera(): void {
  if (!mpMode || mpFreeDrive || !mpSpectating) {
    return;
  }
  mpSpectatorCursor = 0;
  applyMpSpectatorSlot();
  if (mpSpectatorTimer !== null) {
    return;
  }
  mpSpectatorTimer = setInterval(() => {
    if (!mpSpectating) {
      stopMpSpectatorCamera();
      return;
    }
    const rigs = racingRemoteRigs();
    if (rigs.length === 0) {
      return;
    }
    mpSpectatorCursor = (mpSpectatorCursor + 1) % rigs.length;
    applyMpSpectatorSlot();
  }, 4_000);
}

function stopMpSpectatorCamera(): void {
  if (mpSpectatorTimer !== null) {
    clearInterval(mpSpectatorTimer);
    mpSpectatorTimer = null;
  }
  window.__driveViewer?.set_spectator_slot(-1);
}

function prepareMultiplayerLobby(): void {
  if (mpFreeDrive) {
    raceGeneration += 1;
    clearCountdownTimers();
    raceCountdown.hidden = true;
    raceCountdown.textContent = "";
    clearPreRace();
    clearRaceResults();
    stopMpSpectatorCamera();
    racePanel.hidden = true;
    const freeViewer = window.__driveViewer;
    const freeSlot = relay?.slot ?? 0;
    if (freeViewer) {
      freeViewer.place_on_start_grid(freeSlot);
      if (physics) {
        void physics
          .placeOnStartGrid(freeSlot)
          .finally(() => playerState?.clear());
      }
    }
    inputLocked = false;
    updateQuitVoteUi();
    return;
  }
  raceGeneration += 1;
  clearCountdownTimers();
  raceCountdown.hidden = true;
  raceCountdown.textContent = "";
  clearRaceResults();
  const viewer = window.__driveViewer;
  const slot = relay?.slot ?? 0;
  if (viewer && !mpSpectating) {
    viewer.place_on_grid(slot);
    if (physics) {
      void physics.placeOnGrid(slot).finally(() => playerState?.clear());
    }
  }
  if (mpSpectating && (mpPhase === "countdown" || mpPhase === "running")) {
    clearPreRace();
    startMpSpectatorCamera();
    inputLocked = true;
    updateQuitVoteUi();
    return;
  }
  if (mpSpectating) {
    stopMpSpectatorCamera();
  }
  showPreRace();
  updateQuitVoteUi();
}

function handleMultiplayerRaceProgress(message: RaceProgressMessage): void {
  if (!mpMode || mpFreeDrive) {
    return;
  }
  recordMpGridOffset(message.progress);
  mpProgress.set(message.progress.player_id, message.progress);
}

function handleMultiplayerRaceQuitVote(message: RaceQuitVoteMessage): void {
  if (!mpMode || mpFreeDrive) {
    return;
  }
  mpQuitVotes = message.votes;
  mpQuitTotal = message.total;
  updateQuitVoteUi();
}

async function prepareMultiplayerRaceCountdown(generation: number): Promise<void> {
  const viewer = window.__driveViewer;
  if (!viewer) {
    return;
  }
  try {
    if (physics) {
      workerRaceHold = true;
      await reconcileWorkerPause();
      if (generation !== raceGeneration) {
        return;
      }
    }
    resetAiBuffers();
    playerState?.clear();
    aiIgnoreFrames = false;
    const slot = relay?.slot ?? 0;
    viewer.place_on_race_grid(slot);
    if (physics) {
      await physics.placeOnRaceGrid(slot);
      if (generation !== raceGeneration) {
        return;
      }
      playerState?.clear();
    }
  } catch (error) {
    console.warn("multiplayer race grid placement failed", error);
    if (generation === raceGeneration) {
      workerRaceHold = false;
      void reconcileWorkerPause();
    }
    return;
  }
  if (generation !== raceGeneration) {
    return;
  }
  runRaceCountdown(generation);
}

function handleMultiplayerRaceStart(message: RaceStartMessage): void {
  if (!mpMode || mpFreeDrive || relay?.mode !== "race") {
    return;
  }
  mpPhase = "countdown";
  mpRaceId = message.race_id;
  raceLaps = message.laps;
  mpRaceLocked = true;
  resetMpRaceProgress();
  clearRaceResults();
  clearPreRace();
  updateQuitVoteUi();
  const generation = raceGeneration + 1;
  raceGeneration = generation;
  clearCountdownTimers();
  inputLocked = true;
  if (mpSpectating) {
    clearPreRace();
    startMpSpectatorCamera();
    return;
  }
  stopMpSpectatorCamera();
  void prepareMultiplayerRaceCountdown(generation);
}

function handleMultiplayerRaceFinished(message: RaceFinishedMessage): void {
  if (!mpMode || mpFreeDrive) {
    return;
  }
  mpPhase = "finished";
  mpRaceLocked = false;
  clearCountdownTimers();
  raceCountdown.hidden = true;
  raceCountdown.textContent = "";
  if (raceOverlayContent.kind === "countdown") {
    applyRaceOverlay({ kind: "none" });
  }
  inputLocked = true;
  stopMpSpectatorCamera();
  mpQuitVoted = false;
  updateQuitVoteUi();
  showMultiplayerResults(message.progress);
  // Stage the next ready gate beneath the results; dismissing results returns
  // to this overlay with all players unready for the next race.
  showMultiplayerPreRace();
}

function resetAiBuffers(): void {
  aiBuffers.clear();
  aiSmoothedFrames.clear();
  aiRawFrames.clear();
  aiLastRenderMs = 0;
}

function renderAiFrames(
  now: number,
  localState: Float32Array | null,
): void {
  const viewer = window.__driveViewer;
  if (!viewer) {
    return;
  }
  const dtSeconds =
    aiLastRenderMs > 0
      ? Math.min(0.25, Math.max(0, (now - aiLastRenderMs) / 1000))
      : 0;
  aiLastRenderMs = now;
  const localX =
    localState !== null ? localState[SNAPSHOT_STATE.position] : null;
  const localZ =
    localState !== null ? localState[SNAPSHOT_STATE.position + 2] : null;
  const audioCandidates: Array<{
    slot: number;
    state: RemoteEngineState;
    distance: number;
  }> = [];
  for (const [slot, buffer] of aiBuffers) {
    const bufferFrame = aiRenderMode === "raw" ? null : buffer.frame(now);
    const rawFrame =
      aiRenderMode === "raw" ? (aiRawFrames.get(slot) ?? null) : null;
    const render = resolveAiRenderFrame(
      aiRenderMode,
      bufferFrame,
      rawFrame,
      aiSmoothedFrames.get(slot) ?? null,
      dtSeconds,
    );
    if (!render) {
      if (buffer.age(now) > 2000) {
        remoteAudio?.silence(slot);
      }
      continue;
    }
    const { source, drawn } = render;
    if (aiRenderMode === "smooth") {
      aiSmoothedFrames.set(slot, drawn);
    }
    if (aiNoWheels) {
      // Freeze after the pose filter so position and rotation stay smoothed.
      // The debug sample below reads `drawn`, so it records the drawn frame.
      freezeAiWheels(drawn);
    }
    if (aiDebugHistory) {
      const tick =
        source.length > SNAPSHOT_STATE.tick
          ? Math.round(source[SNAPSHOT_STATE.tick])
          : Number.NaN;
      pushBounded(
        aiDebugHistory.rendered,
        sampleRenderedAiPose(slot, source, drawn, now, tick, {
          // The raw diagnostic does not call buffer.frame(), so report the
          // newest frame as fully applied and reuse the buffer's clock metrics.
          alpha: aiRenderMode === "raw" ? 1 : buffer.interpolationAlpha,
          depth: buffer.depth,
          jitter: buffer.jitter,
          offsetMs: buffer.offsetMs,
          age: buffer.age(now),
        }),
        aiDebugHistory.limit,
      );
    }
    try {
      viewer.set_remote_state(slot, drawn);
    } catch (error) {
      console.warn("AI car update failed", error);
    }
    if (localX !== null && localZ !== null) {
      const dx = source[SNAPSHOT_STATE.position] - localX;
      const dz = source[SNAPSHOT_STATE.position + 2] - localZ;
      audioCandidates.push({
        slot,
        state: frameToRemoteState(source),
        distance: Math.hypot(dx, dz),
      });
    }
  }
  if (!remoteAudio) {
    return;
  }
  if (AI_AUDIO_MODE === "nearest") {
    // Multiplayer rigs keep their own per-player slots; only single-player AI
    // uses the dedicated nearest slot.
    if (mpMode) {
      return;
    }
    let nearest: (typeof audioCandidates)[number] | null = null;
    for (const candidate of audioCandidates) {
      if (candidate.distance >= REMOTE_MAX_DISTANCE) {
        continue;
      }
      if (!nearest || candidate.distance < nearest.distance) {
        nearest = candidate;
      }
    }
    if (!nearest) {
      remoteAudio.silence(NEAREST_SLOT);
      return;
    }
    const profile = aiAudioProfiles.get(nearest.slot);
    if (profile) {
      // No-op when the nearest car keeps the current engine profile.
      remoteAudio.setProfile(NEAREST_SLOT, profile.engine, profile.vehicle, profile.car);
    }
    remoteAudio.update(
      NEAREST_SLOT,
      nearest.state,
      nearest.distance,
      dtSeconds,
    );
    return;
  }
  if (audioCandidates.length === 0) {
    return;
  }
  audioCandidates.sort((a, b) => a.distance - b.distance);
  for (let index = 0; index < audioCandidates.length; index += 1) {
    const candidate = audioCandidates[index];
    if (index < AI_AUDIO_VOICES) {
      remoteAudio.update(
        candidate.slot,
        candidate.state,
        candidate.distance,
        dtSeconds,
      );
    } else {
      remoteAudio.silence(candidate.slot);
    }
  }
}

function startRelayUpload(): void {
  stopRelayUpload();
  relayUploadTimer = setInterval(() => {
    if (!relay || !physics || mpSpectating) {
      return;
    }
    const snapshot = physics.reader.readLatest();
    if (!snapshot || snapshot.tick === lastRelayTick) {
      return;
    }
    lastRelayTick = snapshot.tick;
    relay.sendState(relaySeq, snapshot.tick, snapshot.state);
    relaySeq += 1;
  }, 1000 / MULTIPLAYER_SEND_HZ);
}

function stopRelayUpload(): void {
  if (relayUploadTimer !== null) {
    clearInterval(relayUploadTimer);
    relayUploadTimer = null;
  }
}

async function setupMultiplayer(viewer: DriveViewer, info: any): Promise<void> {
  if (!mpMode) {
    netBadge.hidden = true;
    return;
  }
  netBadge.hidden = false;
  if (!physicsWorker || !physics) {
    setNetBadge("Multiplayer needs the COI physics worker", true);
    return;
  }
  const room = normalizeRoomCode(params.get("room"));
  if (!room) {
    setNetBadge("Invalid room code", true);
    return;
  }
  const relayOverride = normalizeRelayUrl(params.get("ws"));
  if (relayOverride) {
    saveRelayUrl(relayOverride);
  }
  // Explicitly set the mode so a hidden flag switch never leaves a previous
  // mode behind in a reused worker. Proxy is the default.
  physics.setRemoteContactMode(contactMode);
  const client = new RelayClient({
    room,
    password: loadRoomPassword(),
    name: loadPlayerName() || "Driver",
    car: info.car.id,
    track: info.asset.id,
    laps: normalizeRaceLaps(params.get("laps")),
    mode: mpModeHint,
  });
  relay = client;
  window.__relay = client;
  client.onRoster = syncRemoteRoster;
  client.onState = handleRelayState;
  client.onPlayerLeft = removeRemotePlayer;
  client.onRaceStart = handleMultiplayerRaceStart;
  client.onRaceProgress = handleMultiplayerRaceProgress;
  client.onRaceQuitVote = handleMultiplayerRaceQuitVote;
  client.onRaceFinished = handleMultiplayerRaceFinished;
  client.onError = (message) => setNetBadge(`Multiplayer: ${message}`, true);
  client.onClose = () => setNetBadge("Multiplayer disconnected", true);
  setNetBadge(`Room ${room} · connecting…`);

  try {
    const welcome = await client.connect();
    // The relay's room mode is authoritative; the URL `mode` is only a hint
    // used for the join request.
    mpFreeDrive = welcome.mode !== "race";
    const self = welcome.players.find(
      (player) => player.id === welcome.player_id,
    );
    raceLaps = welcome.laps;
    mpProgress.clear();
    mpGridOffsets.clear();
    for (const entry of welcome.race.progress) {
      recordMpGridOffset(entry);
      mpProgress.set(entry.player_id, entry);
    }
    viewer.set_local_slot(welcome.slot);
    if (mpFreeDrive) {
      mpSpectating = false;
      mpPhase = "lobby";
      mpRaceLocked = false;
      setBodyVisible(true);
      viewer.place_on_start_grid(welcome.slot);
      await physics?.placeOnStartGrid(welcome.slot);
      playerState?.clear();
      clearPreRace();
      clearRaceResults();
      clearCountdownTimers();
      stopMpSpectatorCamera();
      racePanel.hidden = true;
      inputLocked = false;
      updateQuitVoteUi();
    } else {
      mpSpectating = self?.spectating ?? false;
      mpPhase = welcome.race.phase;
      mpRaceId = welcome.race.race_id;
      mpRaceLocked = mpPhase === "countdown" || mpPhase === "running";
      if (mpSpectating) {
        setBodyVisible(false);
      } else {
        viewer.place_on_grid(welcome.slot);
        await physics?.placeOnGrid(welcome.slot);
        // Grid placement keeps the tick; reset the player timeline around it.
        playerState?.clear();
      }
    }
    for (const state of welcome.states) {
      handleRelayState({
        type: "state",
        player_id: state.player_id,
        seq: state.seq,
        tick: state.tick,
        state: state.state,
      });
    }
    lastRelayTick = -1;
    startRelayUpload();
    if (!mpFreeDrive) {
      if (mpPhase === "countdown" || mpPhase === "running") {
        clearPreRace();
        inputLocked = true;
        if (mpSpectating) {
          startMpSpectatorCamera();
        }
      } else {
        prepareMultiplayerLobby();
      }
    }
    setNetBadge(
      `Room ${welcome.room} · ${client.players.length}/${welcome.max_players} · linked`,
    );
  } catch (error) {
    setNetBadge(
      `Multiplayer: ${error instanceof Error ? error.message : String(error)}`,
      true,
    );
    stopRelayUpload();
    client.close();
    relay = null;
  }
}

function xrOverlayApi(): XrOverlayApi | null {
  return (window.__driveViewer as unknown as XrOverlayApi | undefined) ?? null;
}

function setXrOverlayVisible(visible: boolean): void {
  try {
    xrOverlayApi()?.set_xr_overlay_visible?.(visible);
  } catch (error) {
    console.warn("race overlay visibility failed", error);
  }
}

function uploadRaceOverlayTexture(): void {
  const ctx = raceOverlayCtx;
  const api = xrOverlayApi();
  if (!ctx || typeof api?.set_xr_overlay_texture !== "function") {
    return;
  }
  try {
    const image = ctx.getImageData(0, 0, raceOverlay.width, raceOverlay.height);
    api.set_xr_overlay_texture(
      raceOverlay.width,
      raceOverlay.height,
      new Uint8Array(
        image.data.buffer,
        image.data.byteOffset,
        image.data.byteLength,
      ),
    );
  } catch (error) {
    console.warn("race overlay texture upload failed", error);
  }
}

function traceRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
): void {
  const r = Math.max(0, Math.min(radius, width / 2, height / 2));
  const rounded = ctx as CanvasRenderingContext2D & {
    roundRect?: (
      x: number,
      y: number,
      width: number,
      height: number,
      radii: number,
    ) => void;
  };
  ctx.beginPath();
  if (typeof rounded.roundRect === "function") {
    rounded.roundRect(x, y, width, height, r);
    return;
  }
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + width - r, y);
  ctx.quadraticCurveTo(x + width, y, x + width, y + r);
  ctx.lineTo(x + width, y + height - r);
  ctx.quadraticCurveTo(x + width, y + height, x + width - r, y + height);
  ctx.lineTo(x + r, y + height);
  ctx.quadraticCurveTo(x, y + height, x, y + height - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function drawRaceOverlayCountdown(step: RaceOverlayCountdownStep): void {
  const ctx = raceOverlayCtx;
  if (!ctx) {
    return;
  }
  const width = raceOverlay.width;
  const height = raceOverlay.height;
  ctx.clearRect(0, 0, width, height);

  const green = step === "GO";
  // Red lamps accumulate as the sequence advances: 1 -> 1 ... 5 -> 5.
  // GO lights all five lamps green.
  const litCount = green ? 5 : Number(step);
  const litColor = green ? "#22c55e" : "#ef4444";
  const housingColor = green ? "#052e16" : "#450a0a";
  const offColor = green ? "#0b2a18" : "#2a1212";
  const radius = 22;
  const gap = 60;
  const count = 5;
  const centerX = width / 2;
  const lampY = height / 2;
  const span = (count - 1) * gap + radius * 2;
  const paddingX = radius + 10;
  const paddingY = radius + 2;
  const boxWidth = span + paddingX * 2;
  const boxHeight = radius * 2 + paddingY * 2;
  const boxX = centerX - boxWidth / 2;
  const boxY = lampY - boxHeight / 2;
  // Fully rounded ends keep the housing a tight pill around the lamps.
  const boxRadius = boxHeight / 2;

  ctx.fillStyle = "rgba(8, 10, 13, 0.78)";
  traceRoundedRect(ctx, boxX, boxY, boxWidth, boxHeight, boxRadius);
  ctx.fill();
  ctx.strokeStyle = "#3a4350";
  ctx.lineWidth = 2;
  traceRoundedRect(
    ctx,
    boxX + 1,
    boxY + 1,
    boxWidth - 2,
    boxHeight - 2,
    boxRadius - 1,
  );
  ctx.stroke();

  for (let index = 0; index < count; index += 1) {
    const x = centerX + (index - (count - 1) / 2) * gap;
    ctx.beginPath();
    ctx.arc(x, lampY, radius, 0, Math.PI * 2);
    ctx.fillStyle = housingColor;
    ctx.fill();
    ctx.beginPath();
    ctx.arc(x, lampY, radius - 5, 0, Math.PI * 2);
    ctx.fillStyle = index < litCount ? litColor : offColor;
    ctx.fill();
  }
}

function drawRaceOverlayResults(rows: RaceResultRow[]): void {
  const ctx = raceOverlayCtx;
  if (!ctx) {
    return;
  }
  const width = raceOverlay.width;
  const height = raceOverlay.height;
  ctx.clearRect(0, 0, width, height);
  ctx.fillStyle = "rgba(8, 10, 13, 0.94)";
  traceRoundedRect(ctx, 20, 12, width - 40, height - 24, 18);
  ctx.fill();
  ctx.strokeStyle = "#3a4350";
  ctx.lineWidth = 2;
  traceRoundedRect(ctx, 21, 13, width - 42, height - 26, 17);
  ctx.stroke();

  ctx.fillStyle = "#f8fafc";
  ctx.font = "700 30px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.fillText("RACE OVER", 44, 44);
  ctx.strokeStyle = "#2a303a";
  ctx.beginPath();
  ctx.moveTo(44, 64);
  ctx.lineTo(width - 44, 64);
  ctx.stroke();

  const visibleRows = rows.slice(0, 5);
  visibleRows.forEach((row, index) => {
    const y = 86 + index * 30;
    if (row.name === "You") {
      ctx.fillStyle = "rgba(56, 189, 248, 0.16)";
      ctx.fillRect(36, y - 13, width - 72, 26);
    }
    ctx.font = "18px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
    ctx.textBaseline = "middle";
    ctx.fillStyle = "#8f9bab";
    ctx.textAlign = "left";
    ctx.fillText(`P${row.position}`, 48, y);
    ctx.fillStyle = "#f8fafc";
    ctx.fillText(row.name, 100, y);
    ctx.fillStyle = "#cbd5e1";
    ctx.textAlign = "right";
    ctx.fillText(`${row.laps} ${row.laps === 1 ? "lap" : "laps"}`, 372, y);
    ctx.fillText(row.timeText, 468, y);
  });

  if (rows.length > visibleRows.length) {
    ctx.fillStyle = "#8f9bab";
    ctx.font = "14px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    ctx.fillText(`+${rows.length - visibleRows.length} more`, width - 48, height - 24);
  }
}

function raceOverlayKey(content: RaceOverlayContent): string {
  if (content.kind === "countdown") {
    return `countdown:${content.step}`;
  }
  if (content.kind === "results") {
    return `results:${content.rows
      .map((row) => `${row.position}:${row.name}:${row.laps}:${row.timeText}`)
      .join("|")}`;
  }
  return "none";
}

function applyRaceOverlay(content: RaceOverlayContent): void {
  raceOverlayContent = content;
  const key = raceOverlayKey(content);
  if (key === lastRaceOverlayKey && content.kind !== "none") {
    return;
  }
  lastRaceOverlayKey = key;

  if (content.kind === "none") {
    raceOverlay.hidden = true;
    raceOverlay.dataset.state = "none";
    raceOverlayCtx?.clearRect(0, 0, raceOverlay.width, raceOverlay.height);
    setXrOverlayVisible(false);
    return;
  }

  if (content.kind === "countdown") {
    drawRaceOverlayCountdown(content.step);
    raceOverlay.hidden = false;
    raceOverlay.dataset.state = content.step;
  } else {
    drawRaceOverlayResults(content.rows);
    // Flat race results stay in #race-results; the canvas feeds the XR quad.
    raceOverlay.hidden = true;
    raceOverlay.dataset.state = "results";
  }
  setXrOverlayVisible(true);
  uploadRaceOverlayTexture();
}

function configureRaceOverlayAnchor(target: DriveViewer): void {
  const api = target as unknown as XrOverlayApi & {
    cockpit_camera?: () => string;
  };
  if (typeof api.set_xr_overlay_anchor !== "function") {
    return;
  }
  let eye: [number, number, number] = [0, 0.55, 0];
  let point: [number, number, number] = [0, 0.5, -1];
  try {
    const shot = JSON.parse(api.cockpit_camera?.() ?? "null") as {
      eye?: number[];
      target?: number[];
    } | null;
    if (shot && Array.isArray(shot.eye) && Array.isArray(shot.target)) {
      eye = [shot.eye[0], shot.eye[1], shot.eye[2]];
      point = [shot.target[0], shot.target[1], shot.target[2]];
    }
  } catch (error) {
    console.warn("cockpit overlay anchor fallback", error);
  }
  const dx = point[0] - eye[0];
  const dy = point[1] - eye[1];
  const dz = point[2] - eye[2];
  const length = Math.hypot(dx, dy, dz);
  const fx = length > 1e-6 ? dx / length : 0;
  const fy = length > 1e-6 ? dy / length : 0;
  const fz = length > 1e-6 ? dz / length : -1;
  try {
    api.set_xr_overlay_anchor(
      eye[0] + fx * 0.85,
      eye[1] + fy * 0.85 - 0.18,
      eye[2] + fz * 0.85,
      0.5,
      0.25,
    );
  } catch (error) {
    console.warn("cockpit overlay anchor unavailable", error);
  }
}

function clearRaceResults(): void {
  resultsShown = false;
  resultsSignature = "";
  raceResults.hidden = true;
  raceResultsRows.replaceChildren();
  applyRaceOverlay({ kind: "none" });
}

function clearPreRace(): void {
  preraceShown = false;
  racePrerace.hidden = true;
  racePreraceField.replaceChildren();
}

/**
 * Shows the ready gate. In single-player this is the grid/field; in
 * multiplayer it is the live room roster with ready ticks and the room laps.
 * The worker stays paused in its Held phase until the countdown starts.
 */
function showPreRace(): void {
  if (mpMode) {
    showMultiplayerPreRace();
    return;
  }
  if (!raceDirector) {
    clearPreRace();
    return;
  }
  const view = raceDirector.view();
  racePreraceField.replaceChildren();
  for (const car of view.cars) {
    const item = preraceRow(
      `P${car.position}`,
      car.isPlayer ? "You" : `AI ${car.slot}`,
      car.isPlayer,
      "",
    );
    racePreraceField.append(item);
  }
  const laps = view.totalLaps;
  const cars = view.cars.length;
  racePreraceMeta.textContent = `${laps} ${laps === 1 ? "lap" : "laps"} · ${cars} ${
    cars === 1 ? "car" : "cars"
  }`;
  raceReadyButton.textContent = "Ready / Start";
  raceReadyButton.disabled = false;
  raceReadyButton.setAttribute("aria-pressed", "false");
  racePrerace.hidden = false;
  preraceShown = true;
  inputLocked = true;
}

function preraceRow(
  position: string,
  name: string,
  isPlayer: boolean,
  status: string,
): HTMLLIElement {
  const item = document.createElement("li");
  item.className = "race-prerace-row";
  if (isPlayer) {
    item.classList.add("is-player");
  }
  item.setAttribute("data-testid", "race-prerace-row");

  const positionLabel = document.createElement("span");
  positionLabel.className = "race-prerace-position";
  positionLabel.textContent = position;

  const nameLabel = document.createElement("span");
  nameLabel.className = "race-prerace-name";
  nameLabel.textContent = name;

  const statusLabel = document.createElement("span");
  statusLabel.className = "race-prerace-status";
  statusLabel.textContent = status;

  item.append(positionLabel, nameLabel, statusLabel);
  return item;
}

function showMultiplayerPreRace(): void {
  if (mpFreeDrive || !relay) {
    clearPreRace();
    return;
  }
  const rows = lobbyRows(relay.players, relay.playerId);
  racePreraceField.replaceChildren();
  for (const row of rows) {
    const status = row.spectating
      ? "watching"
      : row.ready
        ? "ready"
        : "—";
    const item = preraceRow(
      `P${row.slot + 1}`,
      row.isSelf ? `${row.name} (you)` : row.name,
      row.isSelf,
      status,
    );
    item.setAttribute("data-ready", row.ready ? "1" : "0");
    item.setAttribute("data-spectating", row.spectating ? "1" : "0");
    racePreraceField.append(item);
  }
  const racing = racingPlayerCount(relay.players);
  racePreraceMeta.textContent = `${relay.laps} ${
    relay.laps === 1 ? "lap" : "laps"
  } · ${racing} ${racing === 1 ? "racer" : "racers"}`;
  const self = relay.players.find((player) => player.id === relay.playerId);
  const allowed = canToggleReady(self, mpPhase, mpRaceLocked);
  raceReadyButton.textContent = self?.ready ? "Cancel ready" : "Ready";
  raceReadyButton.disabled = !allowed;
  raceReadyButton.setAttribute("aria-pressed", self?.ready ? "true" : "false");
  racePrerace.hidden = false;
  preraceShown = true;
  inputLocked = true;
}

function toggleMultiplayerReady(): void {
  if (!mpMode || !relay || resultsShown) {
    return;
  }
  const self = relay.players.find((player) => player.id === relay.playerId);
  const next = nextReadyValue(self, mpPhase, mpRaceLocked);
  if (next === null) {
    return;
  }
  relay.sendReady(next);
  if (self) {
    self.ready = next;
  }
  if (preraceShown) {
    showMultiplayerPreRace();
  }
}

function updateQuitVoteUi(
  votes = mpQuitVotes,
  total = mpQuitTotal,
): void {
  raceQuitVoteButton.hidden = !(
    mpMode &&
    !mpFreeDrive &&
    !mpSpectating &&
    (mpPhase === "countdown" || mpPhase === "running")
  );
  raceQuitVoteButton.disabled = mpQuitVoted;
  raceQuitVoteButton.classList.toggle("is-voted", mpQuitVoted);
  raceQuitVotesLabel.hidden = !raceQuitVoteButton.hidden;
  raceQuitVotesLabel.textContent =
    total > 0 ? `Quit ${votes}/${total}` : mpQuitVoted ? "Quit vote sent" : "";
}

function requestQuitVote(): void {
  if (!relay || !mpMode || mpFreeDrive || mpQuitVoted) {
    return;
  }
  if (mpPhase !== "countdown" && mpPhase !== "running") {
    return;
  }
  mpQuitVoted = true;
  relay.sendRaceQuitVote(mpRaceId, true);
  updateQuitVoteUi();
}

function multiplayerStandings() {
  if (!relay) {
    return [];
  }
  return computeRaceStandings({
    totalLaps: raceLaps,
    layoutLength: mpLayoutLength,
    selfId: relay.playerId,
    players: relay.players,
    progress: [...mpProgress.values()],
    gridOffsets: mpGridOffsets,
  });
}

function showMultiplayerResults(
  progress: RaceProgressInfo[],
): void {
  mpProgress.clear();
  for (const entry of progress) {
    mpProgress.set(entry.player_id, entry);
  }
  const standings = multiplayerStandings();
  showResultRows(standingsToResultRows(standings, raceLaps));
}

function requestRaceReady(): void {
  if (!preraceShown || mpFreeDrive) {
    return;
  }
  if (mpMode) {
    toggleMultiplayerReady();
    return;
  }
  if (!localRace) {
    return;
  }
  clearPreRace();
  const generation = raceGeneration + 1;
  raceGeneration = generation;
  clearCountdownTimers();
  raceCountdown.hidden = true;
  raceCountdown.textContent = "";
  inputLocked = true;
  runRaceCountdown(generation);
}

function showRaceResults(view: RaceView): void {
  showResultRows(buildRaceResultRows(view));
}

function showResultRows(rows: RaceResultRow[]): void {
  raceResultsRows.replaceChildren();
  for (const row of rows) {
    const item = document.createElement("li");
    item.className = "race-result-row";
    if (row.isPlayer === true || row.name === "You") {
      item.classList.add("is-player");
    }
    item.setAttribute("data-testid", "race-result-row");

    const position = document.createElement("span");
    position.className = "race-result-position";
    position.textContent = `P${row.position}`;

    const name = document.createElement("span");
    name.className = "race-result-name";
    name.textContent = row.name;

    const laps = document.createElement("span");
    laps.className = "race-result-laps";
    laps.textContent = `${row.laps} ${row.laps === 1 ? "lap" : "laps"}`;

    const time = document.createElement("span");
    time.className = "race-result-time";
    time.textContent = row.timeText;

    item.append(position, name, laps, time);
    raceResultsRows.append(item);
  }
  raceResults.hidden = false;
  resultsShown = true;
  resultsSignature = raceResultSignature(rows);
  applyRaceOverlay({ kind: "results", rows });
}

function clearCountdownTimers(): void {
  for (const timer of countdownTimers) {
    timer.done = true;
    if (timer.id !== null) {
      clearTimeout(timer.id);
      timer.id = null;
    }
  }
  countdownTimers = [];
}

function startCountdownTimer(timer: CountdownTimer): void {
  timer.startedAtMs = performance.now();
  timer.id = setTimeout(() => {
    timer.id = null;
    if (timer.done) {
      return;
    }
    timer.done = true;
    timer.remainingMs = 0;
    timer.callback();
  }, timer.remainingMs);
}

function scheduleCountdownTimer(delay: number, callback: () => void): void {
  const timer: CountdownTimer = {
    id: null,
    callback,
    remainingMs: Math.max(0, delay),
    startedAtMs: performance.now(),
    paused: false,
    done: false,
  };
  countdownTimers.push(timer);
  if (gamePaused) {
    timer.paused = true;
  } else {
    startCountdownTimer(timer);
  }
}

function pauseCountdownTimers(nowMs: number = performance.now()): void {
  for (const timer of countdownTimers) {
    if (timer.done || timer.paused) {
      continue;
    }
    if (timer.id !== null) {
      clearTimeout(timer.id);
      timer.id = null;
      timer.remainingMs = Math.max(
        0,
        timer.remainingMs - (nowMs - timer.startedAtMs),
      );
    }
    timer.paused = true;
  }
}

function resumeCountdownTimers(): void {
  for (const timer of countdownTimers) {
    if (timer.done || !timer.paused) {
      continue;
    }
    timer.paused = false;
    startCountdownTimer(timer);
  }
}

function isOtherModalDialogOpen(): boolean {
  return document.querySelector("dialog[open]:not(#app-menu)") !== null;
}

function isDevMenuOpen(): boolean {
  return document.body.classList.contains("dev-menu-open");
}

function suspendPausedMedia(): void {
  audio?.suspend();
  remoteAudio?.suspend();
  const ctx = startBeepAudioContext;
  if (ctx && ctx.state === "running") {
    void ctx.suspend().catch(() => {
      // The beep context is optional; ignore suspend failures.
    });
  }
}

function resumePausedMedia(): void {
  if (document.hidden) {
    return;
  }
  if (audio) {
    void audio
      .resume()
      .then(() => updateAudioButton())
      .catch((error) => console.warn("audio resume unavailable", error));
  }
  if (remoteAudio) {
    void remoteAudio.resume();
  }
  if (audioEnabled) {
    armAudioGesture();
  }
}

function writeNeutralWorkerInput(): void {
  if (!physicsWorker || !physics) {
    return;
  }
  try {
    physics.writeInput({
      steering: 0,
      throttle: 0,
      brake: 0,
      clutch: 1,
      gear,
      handbrake: 0,
      buttons: 0,
    });
  } catch {
    // The worker may be disposing during pagehide.
  }
}

function syncPausedWheelButtons(): void {
  for (const name of GAMEPAD_MENU_BUTTONS) {
    wheelButtons.set(name, wheelChannel(name) > 0.5);
  }
}

function reconcileWorkerPause(): Promise<void> {
  workerPauseChain = workerPauseChain
    .then(async () => {
      while (physics && physicsWorker) {
        const desired = workerRaceHold || gamePaused;
        if (workerPauseApplied === desired) {
          break;
        }
        try {
          if (desired) {
            await physics.pause();
          } else {
            await physics.resume();
          }
          workerPauseApplied = desired;
        } catch (error) {
          console.warn("physics pause state failed", error);
          break;
        }
      }
    })
    .catch((error) => {
      console.warn("physics pause chain failed", error);
    });
  return workerPauseChain;
}

function syncWheelFfbGate(): void {
  wheel?.setFfbActive(
    activeDrivingSource === "wheel" && !gamePaused && !document.hidden,
  );
}

function reconcileGamePause(): void {
  const next =
    !mpMode &&
    (document.hidden ||
      Boolean(appMenuController?.isOpen()) ||
      isOtherModalDialogOpen());
  if (next === gamePaused) {
    return;
  }
  gamePaused = next;
  appMenuController?.setPaused(next);
  syncWheelFfbGate();
  const nowMs = performance.now();
  if (next) {
    raceDirector?.pause(nowMs);
    pauseCountdownTimers(nowMs);
    suspendPausedMedia();
    keys.clear();
    queuedShift = 0;
    queuedNeutral = false;
    queuedReverse = false;
    shiftTimer = 0;
    steer = 0;
    previousForward = false;
    previousReverse = false;
    previousPadThrottle = 0;
    previousPadBrake = 0;
    previousWheelThrottle = 0;
    wheelButtons.clear();
    writeNeutralWorkerInput();
  } else {
    raceDirector?.resume(nowMs);
    resumeCountdownTimers();
    resumePausedMedia();
  }
  void reconcileWorkerPause();
}

function togglePauseMenu(): void {
  if (!appMenuController) {
    return;
  }
  if (appMenuController.isOpen()) {
    appMenuController.close();
  } else {
    appMenuController.open();
  }
  reconcileGamePause();
}

function ensureStartBeepAudioContext(): AudioContext | null {
  if (!audioEnabled || audioMuted) {
    return null;
  }
  try {
    const Ctor =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext })
        .webkitAudioContext;
    if (!Ctor) {
      return null;
    }
    if (!startBeepAudioContext) {
      startBeepAudioContext = new Ctor();
    }
    if (startBeepAudioContext.state === "suspended") {
      // Without a gesture the browser may refuse to resume. Best effort only.
      void startBeepAudioContext.resume().catch(() => {
        // The beep is optional; leave the context for a later gesture.
      });
    }
    return startBeepAudioContext;
  } catch (error) {
    console.warn("start beep audio unavailable", error);
    return null;
  }
}

function playStartLightBeep(green: boolean): void {
  if (!audioEnabled || audioMuted) {
    return;
  }
  const ctx = ensureStartBeepAudioContext();
  if (!ctx) {
    return;
  }
  try {
    const now = ctx.currentTime;
    const duration = green ? 0.45 : 0.12;
    const oscillator = ctx.createOscillator();
    const gain = ctx.createGain();
    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(green ? 990 : 660, now);
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(green ? 0.2 : 0.12, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);
    oscillator.connect(gain).connect(ctx.destination);
    oscillator.start(now);
    oscillator.stop(now + duration + 0.02);
  } catch (error) {
    console.warn("start light beep failed", error);
  }
}

function runRaceCountdown(generation: number): void {
  clearCountdownTimers();
  const setStep = (step: RaceOverlayCountdownStep) => {
    // The canvas is the visible start-light presentation; keep the DOM label
    // in sync as hidden text for assistive tech and legacy assertions.
    raceCountdown.hidden = true;
    raceCountdown.textContent = step;
    applyRaceOverlay({ kind: "countdown", step });
    playStartLightBeep(step === "GO");
  };
  setStep("1");
  const step = (delay: number, text: RaceOverlayCountdownStep) => {
    scheduleCountdownTimer(delay, () => {
      if (generation !== raceGeneration) {
        return;
      }
      setStep(text);
    });
  };
  step(1_000, "2");
  step(2_000, "3");
  step(3_000, "4");
  step(4_000, "5");
  scheduleCountdownTimer(5_000, () => {
    if (generation !== raceGeneration) {
      return;
    }
    setStep("GO");
    void startRace(generation);
  });
  scheduleCountdownTimer(5_800, () => {
    if (generation !== raceGeneration) {
      return;
    }
    raceCountdown.hidden = true;
    raceCountdown.textContent = "";
    if (raceOverlayContent.kind === "countdown") {
      applyRaceOverlay({ kind: "none" });
    }
  });
}

async function startRace(generation: number): Promise<void> {
  if (!spectatorMode && !mpSpectating) {
    inputLocked = false;
  }
  if (mpMode && mpSpectating) {
    // Spectators keep watching; they never start a local race or report input.
    inputLocked = true;
    return;
  }
  if (!physics) {
    workerRaceHold = false;
    if (generation === raceGeneration) {
      raceDirector?.start();
      if (gamePaused) {
        raceDirector?.pause(performance.now());
      }
      if (mpMode) {
        mpPhase = "running";
        mpLocalStartMs = performance.now();
        updateQuitVoteUi();
      }
    }
    return;
  }
  try {
    await physics.startRace(raceLaps);
    if (generation !== raceGeneration) {
      return;
    }
    workerRaceHold = false;
    await reconcileWorkerPause();
    if (generation !== raceGeneration) {
      return;
    }
    raceDirector?.start();
    if (gamePaused) {
      raceDirector?.pause(performance.now());
    }
    if (mpMode) {
      mpPhase = "running";
      mpLocalStartMs = performance.now();
      updateQuitVoteUi();
    }
  } catch (error) {
    console.warn("race start failed", error);
  }
}

function endLocalRacePreparation(generation: number): void {
  if (racePreparingGeneration === generation) {
    racePreparingGeneration = null;
  }
}

async function prepareLocalRace(): Promise<void> {
  const generation = raceGeneration + 1;
  raceGeneration = generation;
  racePreparingGeneration = generation;
  try {
    clearCountdownTimers();
    raceCountdown.hidden = true;
    raceCountdown.textContent = "";
    clearPreRace();
    inputLocked = true;
    clearRaceResults();
    const viewer = window.__driveViewer;
    if (!viewer) {
      inputLocked = false;
      return;
    }
    if (physics) {
      workerRaceHold = true;
      try {
        // Pause before re-gridding so the placement frames are the only fresh AI
        // frames published before the ready gate.
        await reconcileWorkerPause();
        if (generation !== raceGeneration) {
          return;
        }
      } catch (error) {
        console.warn("race grid placement failed", error);
        if (generation === raceGeneration) {
          workerRaceHold = false;
          void reconcileWorkerPause();
        }
        inputLocked = false;
        return;
      }
    }
    raceDirector?.reset();
    // Drop any frames from a previous run after the worker is paused, then let
    // the placement frames through so the AI are visible on the grid.
    resetAiBuffers();
    playerState?.clear();
    aiIgnoreFrames = false;
    viewer.place_on_race_grid(playerGridSlot);
    if (physics) {
      try {
        await physics.placeOnRaceGrid(playerGridSlot);
        if (generation !== raceGeneration) {
          return;
        }
        // Placement keeps the tick, so drop history explicitly and let the next
        // frame seed the new grid pose instead of interpolating from the old one.
        playerState?.clear();
      } catch (error) {
        console.warn("race grid placement failed", error);
        if (generation === raceGeneration) {
          workerRaceHold = false;
          void reconcileWorkerPause();
        }
        aiIgnoreFrames = false;
        inputLocked = false;
        return;
      }
    }
    if (generation !== raceGeneration) {
      return;
    }
    showPreRace();
  } finally {
    endLocalRacePreparation(generation);
  }
}

function reset() {
  const viewer = window.__driveViewer;
  if (!viewer) return;
  viewer.reset();
  resetAiBuffers();
  playerState?.clear();
  steer = 0;
  gear = 1;
  lastSpeedMps = 0;
  lastRpm = telemetryRpm();
  autoShiftCooldown = 0;
  previousAutoThrottle = 0;
  previousForward = false;
  previousReverse = false;
  previousPadThrottle = 0;
  previousPadBrake = 0;
  previousWheelThrottle = 0;
  wheelGearUntil = 0;
  shiftTimer = 0;
  queuedShift = 0;
  queuedNeutral = false;
  queuedReverse = false;
  heldNumberedGear = 0;
  wheelButtons.clear();
  keys.clear();
  lastFrame = performance.now() / 1000;
  if (localRace) {
    void prepareLocalRace();
  } else if (mpMode) {
    if (mpPhase === "lobby" || mpPhase === "finished") {
      prepareMultiplayerLobby();
    } else if (mpFreeDrive) {
      window.__driveViewer?.place_on_start_grid(relay?.slot ?? 0);
      if (relay && physics) {
        void physics
          .placeOnStartGrid(relay.slot)
          .finally(() => playerState?.clear());
      }
    } else if (relay && physics) {
      void physics.placeOnGrid(relay.slot).finally(() => playerState?.clear());
    }
  } else if (relay && physics) {
    void physics.placeOnGrid(relay.slot).finally(() => playerState?.clear());
  }
}

function telemetryRpm(): number {
  const viewer = window.__driveViewer;
  if (!viewer) {
    return lastRpm;
  }
  try {
    return JSON.parse(viewer.telemetry()).rpm;
  } catch {
    return lastRpm;
  }
}

function wheelChannel(name: string): number {
  const value = wheel?.channels?.[name];
  return typeof value === "number" && Number.isFinite(value)
    ? Math.min(1, Math.max(0, value))
    : 0;
}

function wheelButtonPressed(name: string): boolean {
  const pressed = wheelChannel(name) > 0.5;
  const previous = wheelButtons.get(name) === true;
  wheelButtons.set(name, pressed);
  return pressed && !previous;
}

function updateAutoGear(delta: number, throttle: number, brake: number) {
  autoShiftCooldown = Math.max(0, autoShiftCooldown - delta);
  const kickdown = throttle >= 0.85 && previousAutoThrottle < 0.5;
  previousAutoThrottle = throttle;
  if (gear < 1 || autoShiftCooldown > 0) {
    return;
  }
  const upRpm = redlineRpm * (0.62 + 0.3 * throttle);
  const downRpm = redlineRpm * (0.28 + 0.16 * throttle);
  if (
    gear < maxGear &&
    throttle > 0.05 &&
    brake < 0.1 &&
    lastRpm >= upRpm
  ) {
    gear += 1;
    autoShiftCooldown = 0.35;
    return;
  }
  const lowerRpm =
    gear > 1 ? lastRpm * (gearRatios[gear - 2] / gearRatios[gear - 1]) : lastRpm;
  if (
    gear > 1 &&
    (throttle < 0.5 || brake > 0.1) &&
    lastRpm <= downRpm &&
    lowerRpm < redlineRpm * 0.97
  ) {
    gear -= 1;
    autoShiftCooldown = 0.35;
    return;
  }
  if (
    kickdown &&
    gear > 1 &&
    lastRpm < redlineRpm * 0.55 &&
    lowerRpm < redlineRpm * 0.97
  ) {
    gear -= 1;
    autoShiftCooldown = 0.35;
  }
}

function syncCarSetup(setup: any): void {
  redlineRpm = setup.engine?.redlineRpm ?? redlineRpm;
  if (Array.isArray(setup.drivetrain?.gearRatios) && setup.drivetrain.gearRatios.length > 1) {
    gearRatios = setup.drivetrain.gearRatios;
    maxGear = gearRatios.length;
  }
}

function currentPlayerPosition(): [number, number, number] | null {
  const state = playerState?.latest();
  if (!state || state.length < SNAPSHOT_STATE.position + 3) {
    return lastPlayerPosition;
  }
  const x = state[SNAPSHOT_STATE.position];
  const y = state[SNAPSHOT_STATE.position + 1];
  const z = state[SNAPSHOT_STATE.position + 2];
  if (Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z)) {
    lastPlayerPosition = [x, y, z];
  }
  return lastPlayerPosition;
}

function handleContact(contact: ContactEvent, viewer: DriveViewer): void {
  driveContactEvents += 1;
  window.__driveContactEvents = driveContactEvents;
  const [x, y, z] = contact.point;
  try {
    const effect = viewer as unknown as {
      contact_effect?: (x: number, y: number, z: number, speed: number) => void;
    };
    effect.contact_effect?.(x, y, z, contact.speed);
  } catch (error) {
    // Visual contact feedback is best-effort and must not break the frame loop.
  }
  if (shouldPlayContactSound(contact, currentPlayerPosition())) {
    audio?.playImpact(contact.speed);
  }
}

function createDriveFacade(target: DriveViewer, client: PhysicsClient): DriveViewer {
  let assistPending = false;
  const queueAssists = () => {
    if (assistPending) {
      return;
    }
    assistPending = true;
    queueMicrotask(() => {
      assistPending = false;
      client.setAssists(workerAssists);
    });
  };
  const syncLatest = () => {
    if (!playerState) {
      return;
    }
    // A reset or one-shot simulate can teleport across the timeline. Drop the
    // old history so the delayed frame cannot draw a stale pose, then seed the
    // buffer with the newest raw sample.
    playerState.clear();
    const snapshot = client.reader.readLatest();
    if (!snapshot) {
      return;
    }
    const now = performance.now();
    playerState.push(snapshot, now);
    const state = playerState.latest();
    if (state) {
      target.render_remote(state);
    }
  };
  return new Proxy(target, {
    get(object, property, receiver) {
      switch (property) {
        case "simulate":
          return async (
            seconds: number,
            throttle: number,
            brake: number,
            steering: number,
            requestedGear: number,
          ) => {
            await client.pause();
            try {
              const tick = await client.simulate(
                seconds,
                throttle,
                brake,
                steering,
                requestedGear,
              );
              syncLatest();
              return tick;
            } finally {
              setTimeout(() => void client.resume(), 0);
            }
          };
        case "reset":
          return () => {
            client.writeInput({
              steering: 0,
              throttle: 0,
              brake: 0,
              clutch: 0,
              gear: 1,
              handbrake: 0,
              buttons: 0,
            });
            return client.reset().then(() => syncLatest());
          };
        case "telemetry":
          return () => {
            const base = JSON.parse(object.telemetry());
            base.stepP50Ms = client.diagnostics.stepP50Ms;
            base.stepP99Ms = client.diagnostics.stepP99Ms;
            base.physicsHz = client.diagnostics.physicsHz;
            base.physicsMode = "sab";
            base.workerDroppedTicks = client.diagnostics.droppedTicks;
            base.workerCatchupEvents = client.diagnostics.catchupEvents;
            base.aiCount = client.diagnostics.aiCount;
            return JSON.stringify(base);
          };
        case "apply_car_setup":
          return (json: string) => {
            const result = object.apply_car_setup(json);
            client.applySetup(object.car_setup());
            return result;
          };
        case "reset_car_setup":
          return () => {
            const result = object.reset_car_setup();
            client.resetSetup();
            return result;
          };
        case "set_traction_control":
          return (value: boolean) => {
            object.set_traction_control(value);
            workerAssists.tc = value;
            queueAssists();
          };
        case "set_traction_strength":
          return (value: number) => {
            object.set_traction_strength(value);
            workerAssists.tcStrength = value;
            queueAssists();
          };
        case "set_abs_control":
          return (value: boolean) => {
            object.set_abs_control(value);
            workerAssists.abs = value;
            queueAssists();
          };
        case "set_stability_control":
          return (value: boolean) => {
            object.set_stability_control(value);
            workerAssists.esc = value;
            queueAssists();
          };
        case "set_stability_strength":
          return (value: number) => {
            object.set_stability_strength(value);
            workerAssists.escStrength = value;
            queueAssists();
          };
        case "set_steering_sensitivity":
          return (value: number) => {
            object.set_steering_sensitivity(value);
            workerAssists.steeringSensitivity = value;
            queueAssists();
          };
        case "set_direct_steering":
          return (value: boolean) => {
            (object as unknown as { set_direct_steering?: (enabled: boolean) => void })
              .set_direct_steering?.(value);
            client.setPlayerDirectSteering(value);
          };
        default: {
          const value = Reflect.get(object, property, object);
          return typeof value === "function" ? value.bind(object) : value;
        }
      }
    },
  }) as DriveViewer;
}

function loadAudioPreference(): { enabled: boolean; muted: boolean } {
  try {
    const raw = localStorage.getItem(AUDIO_STORAGE_KEY);
    if (!raw) {
      return { enabled: true, muted: false };
    }
    const value = JSON.parse(raw) as {
      version?: unknown;
      enabled?: unknown;
      muted?: unknown;
    };
    if (value?.version !== 2) {
      return { enabled: true, muted: value?.muted === true };
    }
    return { enabled: value?.enabled === true, muted: value?.muted === true };
  } catch {
    return { enabled: true, muted: false };
  }
}

function saveAudioPreference(): void {
  try {
    localStorage.setItem(
      AUDIO_STORAGE_KEY,
      JSON.stringify({
        version: 2,
        enabled: audioEnabled,
        muted: audioMuted,
      }),
    );
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

function clearAudioGesture(): void {
  audioGestureCleanup?.();
  audioGestureCleanup = null;
}

function armAudioGesture(): void {
  const player = audio;
  if (!player || !audioEnabled || audioGestureCleanup) {
    return;
  }
  // Also arm when the engine is running but its context was suspended by a
  // mobile background; that gesture resumes instead of rebuilding audio.
  if (player.status === "running" && player.contextState === "running") {
    return;
  }
  const onGesture = (event: Event) => {
    const target = event.target;
    if (target instanceof Element && target.closest("#audio-toggle, #dev-audio-toggle, #dev-audio-mute")) {
      return;
    }
    clearAudioGesture();
    if (player.status === "running" && player.contextState !== "running") {
      // The engine is built but its context was suspended (e.g. a mobile
      // background). Resume it and the remote voices instead of starting over.
      void player
        .resume()
        .then(() => remoteAudio?.resume())
        .catch((error) => console.warn("audio resume unavailable", error))
        .finally(updateAudioButton);
      return;
    }
    void startAudio();
  };
  window.addEventListener("pointerdown", onGesture, true);
  window.addEventListener("keydown", onGesture, true);
  audioGestureCleanup = () => {
    window.removeEventListener("pointerdown", onGesture, true);
    window.removeEventListener("keydown", onGesture, true);
  };
}

function updateAudioButton() {
  if (!audio) {
    audioButton.disabled = true;
    audioButton.textContent = "Audio: N/A";
    audioButton.setAttribute("aria-pressed", "false");
    return;
  }
  audioButton.disabled = false;
  if (audio.status === "starting") {
    audioButton.textContent = "Audio: Starting";
  } else if (audio.status === "error") {
    audioButton.textContent = "Audio: Error";
  } else if (audio.status === "running") {
    audioButton.textContent = audio.muted ? "Audio: Muted" : "Audio: On";
  } else if (audioEnabled) {
    audioButton.textContent = "Audio: Tap to start";
  } else {
    audioButton.textContent = "Audio: Off";
  }
  audioButton.setAttribute(
    "aria-pressed",
    String(
      audio.status === "running" &&
        audio.contextState === "running" &&
        !audio.muted,
    ),
  );
}

function updateAiAudioControl(): void {
  const select = document.querySelector<HTMLSelectElement>("#ai-audio-voices");
  if (!select) {
    return;
  }
  select.value = String(clampAiVoices(aiVoiceSetting));
}

function clearRemoteAudio(): void {
  remoteAudio?.dispose();
  remoteAudio = null;
  remoteSharesPlayerContext = false;
  if (window.__remoteAudio) {
    delete window.__remoteAudio;
  }
}

/**
 * Dispose and rebuild the remote opponent voices for the current setting.
 * Player audio owns its context, so this never touches the player engine.
 */
function createRemoteAudio(): void {
  clearRemoteAudio();
  if (!audio || !sessionHasOpponents) {
    return;
  }
  if (AI_AUDIO_MODE === "off" || AI_AUDIO_VOICES <= 0) {
    return;
  }
  // Opponent voices always own their AudioContext. Sharing the player's
  // context let an AI voice failure take the player engine down on mobile
  // browsers, which is why adding an `ai` param could silence the whole session.
  remoteSharesPlayerContext = false;
  const options: RemoteAudioOptions = {
    ...(playerAudioProfile ?? {}),
    mode: AI_AUDIO_MODE === "lite" ? "lite" : "full",
  };
  const instance = new RemoteEngineAudio(options);
  remoteAudio = instance;
  window.__remoteAudio = instance;
  instance.setMuted(audioMuted);
  if (!mpMode) {
    sessionAiRoster.forEach((car, index) => {
      const slot = index + 1;
      aiAudioProfiles.set(slot, { engine: car.engine, vehicle: car.vehicle, car: car.id });
      if (AI_AUDIO_MODE !== "nearest") {
        instance.setProfile(slot, car.engine, car.vehicle, car.id);
      }
    });
  }
  if (audio.status === "running") {
    // Apply a live change immediately without restarting the player engine.
    void instance.start().catch(() => {
      // Local engine audio still works without remote voices.
    });
  }
}

function applyAiVoices(value: number | string): void {
  aiVoiceSetting = saveAiVoices(value);
  const resolution = aiAudioFromVoices(aiVoiceSetting);
  AI_AUDIO_MODE = resolution.mode;
  AI_AUDIO_VOICES = resolution.voices;
  updateAiAudioControl();
  createRemoteAudio();
}

function setupAiAudioControl(): void {
  const select = document.querySelector<HTMLSelectElement>("#ai-audio-voices");
  if (!select) {
    return;
  }
  select.value = String(clampAiVoices(aiVoiceSetting));
  select.addEventListener("change", () => {
    applyAiVoices(select.value);
  });
}

async function startAudio() {
  if (!audio) {
    return;
  }
  try {
    audio.setMuted(audioMuted);
    remoteAudio?.setMuted(audioMuted);
    if (remoteSharesPlayerContext && remoteAudio) {
      // Nearest/lite voices reuse the player's context, so start the player
      // first and let it create the context before the remote engine attaches.
      await audio.start();
      try {
        await remoteAudio.start();
      } catch {
        // Local engine audio still works without remote voices.
      }
    } else {
      // Create both AudioContexts in the same user gesture. Remote failures
      // are isolated so the player engine still plays.
      const playerStart = audio.start();
      const remoteStart = remoteAudio
        ? remoteAudio.start().catch(() => {
            // Local engine audio still works without remote voices.
          })
        : Promise.resolve();
      await playerStart;
      await remoteStart;
    }
    if (audio.status === "running") {
      audioEnabled = true;
      audioMuted = audio.muted;
      saveAudioPreference();
      clearAudioGesture();
    }
  } catch (error) {
    console.warn("audio unavailable", error);
  }
  updateAudioButton();
}

function isEditableTarget(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      target.tagName === "INPUT" ||
      target.tagName === "SELECT" ||
      target.tagName === "TEXTAREA")
  );
}

function getAudioState(): { enabled: boolean; muted: boolean; status: string } {
  return {
    enabled: audioEnabled,
    muted: audioMuted,
    status: audio?.status ?? "unavailable",
  };
}

function toggleAudio(): void {
  if (!audio) {
    return;
  }
  if (audio.status === "running") {
    if (
      audio.contextState !== "running" &&
      !gamePaused &&
      !document.hidden
    ) {
      clearAudioGesture();
      void audio.resume().then(updateAudioButton);
      return;
    }
    audio.toggleMuted();
    audioMuted = audio.muted;
    remoteAudio?.setMuted(audioMuted);
    audioEnabled = true;
    saveAudioPreference();
    updateAudioButton();
  } else if (audio.status !== "starting") {
    void startAudio();
  }
}

function toggleAudioMute(): void {
  if (!audio) {
    return;
  }
  if (audio.status === "running") {
    audio.toggleMuted();
    audioMuted = audio.muted;
    audioEnabled = true;
  } else {
    audioMuted = !audioMuted;
    audio.setMuted(audioMuted);
    remoteAudio?.setMuted(audioMuted);
  }
  saveAudioPreference();
  updateAudioButton();
}

async function loadDialTexture(
  file: string,
  apply: (width: number, height: number, rgba: Uint8Array) => void,
): Promise<void> {
  try {
    const url = new URL(`../assets/${file}`, import.meta.url);
    const response = await fetch(url);
    if (!response.ok) {
      throw new Error(`${file} returned ${response.status}`);
    }
    const bitmap = await createImageBitmap(await response.blob());
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext("2d");
    if (!context) {
      throw new Error(`could not create ${file} texture context`);
    }
    context.drawImage(bitmap, 0, 0);
    bitmap.close();
    const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
    apply(canvas.width, canvas.height, new Uint8Array(pixels.buffer));
  } catch (error) {
    console.warn(`${file} texture unavailable`, error);
  }
}

async function boot() {
  status.textContent = "starting";
  if (await setupPwa()) {
    return;
  }
  status.textContent = "loading wasm";
  await init(versionedWasmUrl("../pkg/sim_render_bg.wasm"));

  status.textContent = "loading packs";
  const trackPackPromise =
    trackParam === EDITOR_TRACK_ID
      ? loadEditorTrackPack()
      : trackParam === TRACK_ED_TRACK_ID
        ? loadTrackEdPack()
        : loadPack(TRACK_URL);
  const [trackPack, carPack] = await Promise.all([
    trackPackPromise,
    loadPack(CAR_URL),
  ]);

  resizeCanvas();
  // T3e: build the hidden WebGL2 XR context up front. The dual viewer uses it
  // for the external renderer, and the XRWebGLLayer wraps the same context.
  let xrCanvas: HTMLCanvasElement | null = null;
  let xrGl: WebGL2RenderingContext | null = null;
  try {
    const candidate = document.createElement("canvas");
    candidate.width = 1024;
    candidate.height = 768;
    candidate.style.display = "none";
    const gl = candidate.getContext("webgl2", {
      xrCompatible: true,
      alpha: false,
      antialias: false,
      depth: true,
      stencil: false,
    }) as WebGL2RenderingContext | null;
    if (gl) {
      xrCanvas = candidate;
      xrGl = gl;
    }
  } catch (error) {
    console.warn("[vr] WebGL2 XR canvas unavailable", error);
  }
  status.textContent = "creating physics";
  const hasRace = trackPack.manifest.entrypoints.race != null;
  const aiCount = resolveAiCount(hasRace);
  const aiPace = resolveAiPace();
  const aiRoster =
    hasRace && !mpMode && !soloMode
      ? selectAiRoster(
          selectedCategory,
          carPack.manifest.id,
          aiCount,
          opponentsMode,
        )
      : [];
  const aiPackBytes = new Map<string, Uint8Array>();
  const aiPackUrls = new Map<string, string>();
  for (const car of aiRoster) {
    if (car.id === carPack.manifest.id) {
      aiPackBytes.set(car.id, carPack.bytes);
      continue;
    }
    aiPackUrls.set(car.id, withPackVersion(car.url, APP_VERSION));
  }
  const uniqueAiUrls = [...new Set(aiPackUrls.values())];
  await Promise.all(
    uniqueAiUrls.map(async (url) => {
      const pack = await loadPack(url);
      for (const [carId, carUrl] of aiPackUrls) {
        if (carUrl === url) {
          aiPackBytes.set(carId, pack.bytes);
        }
      }
    }),
  );
  const aiSlotPacks = Array.from(
    { length: aiCount },
    (_, index) => {
      const car = aiRoster[index];
      return car ? aiPackBytes.get(car.id) ?? carPack.bytes : carPack.bytes;
    },
  );
  const playerPaintable = catalogCar?.paintable === true;
  const aiPaintable = aiRoster.map((car) => car.paintable === true);
  let slotCarPacks: Uint8Array[];
  let slotPaintable: boolean[];
  if (mpMode) {
    slotCarPacks = Array.from({ length: REMOTE_SLOTS + 1 }, () => carPack.bytes);
    slotPaintable = Array.from(
      { length: REMOTE_SLOTS + 1 },
      () => playerPaintable,
    );
  } else if (aiCount > 0) {
    slotCarPacks = [carPack.bytes, ...aiSlotPacks];
    slotPaintable = [playerPaintable, ...aiPaintable];
  } else {
    slotCarPacks = [carPack.bytes];
    slotPaintable = [playerPaintable];
  }
  const spectatorSlot = resolveSpectatorSlot(
    params.get("spectate"),
    aiCount,
    mpMode,
    soloMode,
  );
  spectatorMode = spectatorSlot !== null;
  // Lazily attach the external/XR renderer on the first Enter VR. Keep the
  // exact inputs `prepare_xr` needs so the page can rebuild it on demand.
  const xrSource = {
    trackPackBytes: trackPack.bytes,
    slotCarPacks,
    carBay,
    tuningJson: storedDevTuning ?? undefined,
    remoteSlots: mpMode ? REMOTE_SLOTS : aiCount,
    carPaint,
    slotPaintable,
  };
  // Default Drive renders authored `tree_placements` card trees automatically
  // when the pack has them (the renderer detects them in the scene build).
  // `?trees=conifer` asks for procedural Klamtii conifer mass on tracks without
  // authored placements; authored placements still take precedence.
  const treeParam = params.get("trees");
  const coniferTrees = treeParam === "conifer";
  let viewer: DriveViewer = coniferTrees
    ? await DriveViewer.create_with_trees(
        canvas,
        xrSource.trackPackBytes,
        xrSource.slotCarPacks,
        xrSource.carBay,
        xrSource.tuningJson,
        xrSource.remoteSlots,
        xrSource.carPaint,
        xrSource.slotPaintable,
        "conifer",
      )
    : await DriveViewer.create(
        canvas,
        xrSource.trackPackBytes,
        xrSource.slotCarPacks,
        xrSource.carBay,
        xrSource.tuningJson,
        xrSource.remoteSlots,
        xrSource.carPaint,
        xrSource.slotPaintable,
      );
  if (coniferTrees) {
    const treeMassRaw = params.get("treeMass");
    if (treeMassRaw !== null) {
      const treeMassParam = Number(treeMassRaw);
      if (Number.isFinite(treeMassParam) && treeMassParam >= 0) {
        viewer.set_tree_mass(Math.trunc(treeMassParam));
      }
    }
    const treeQuality = (
      params.get("treeQuality") ??
      params.get("quality") ??
      ""
    ).toLowerCase();
    if (
      treeQuality === "low" ||
      treeQuality === "medium" ||
      treeQuality === "high"
    ) {
      viewer.set_vegetation_tier(treeQuality);
    }
  } else if (
    treeParam === "high" ||
    treeParam === "low" ||
    treeParam === "cards"
  ) {
    viewer.set_tree_detail(treeParam);
  }
  if (collisionDebug) {
    viewer.set_collision_debug(true);
  }
  saveSelectedBay(carBay, categoryCars.length);

  const info = JSON.parse(viewer.info());
  const cockpitCarId = info.car.id;
  const storedCockpitShot = loadCockpitShot(cockpitCarId);
  if (storedCockpitShot) {
    applyCockpitShot(viewer, storedCockpitShot);
  }
  configureRaceOverlayAnchor(viewer);
  const initial = JSON.parse(viewer.telemetry());
  const raceView = JSON.parse(viewer.race());
  raceSectorCount =
    raceView.available && Array.isArray(raceView.sectors)
      ? raceView.sectors.length
      : 0;
  mpLayoutLength =
    raceView.available && raceView.layout
      ? raceLayoutLength(raceView.layout)
      : 0;
  // The worker resolves the start grid from track metadata; the race view no
  // longer carries a grid array. The requested AI field is already zero for
  // non-race sessions, so use it directly.
  const effectiveAiCount = aiCount;
  playerGridSlot = effectiveAiCount;
  const aiSlots = Array.from(
    { length: effectiveAiCount },
    (_, index) => index + 1,
  );
  const configuredRaceLaps = hasRace && raceView.available
    ? resolveRaceLaps()
    : DEFAULT_RACE_LAPS;
  const configuredRaceDirector =
    hasRace && !mpMode && !soloMode && raceView.available
      ? new RaceDirector({
          totalLaps: configuredRaceLaps,
          layoutLength: raceLayoutLength(raceView.layout),
          aiSlots,
          startOrder: [...aiSlots, 0],
        })
      : null;
  const setup = JSON.parse(viewer.car_setup());
  syncCarSetup(setup);
  lastRpm = initial.rpm;
  asset.textContent = `${info.asset.id} + ${info.car.id} · ${initial.carColor}`;

  // Player audio is independent of the physics worker. Create it before the
  // worker starts so a worker failure (or a slow AI field init) cannot leave
  // the session silent. Opponent voices are only added once the worker is up.
  const carOption = findCar(carPack.manifest.id);
  playerAudioProfile = carOption
    ? { engine: carOption.engine, vehicle: carOption.vehicle, car: carOption.id }
    : undefined;
  audio = new EngineSimAudio(playerAudioProfile);
  sessionHasOpponents = mpMode || (!soloMode && aiCount > 0);
  sessionAiRoster = aiRoster;
  if (storedTuning?.audio) {
    audio.applyTuning(storedTuning.audio);
  }
  audio.setMuted(audioMuted);
  window.__driveAudio = audio;
  updateAudioButton();
  armAudioGesture();
  document.addEventListener("visibilitychange", () => {
    reconcileGamePause();
    syncWheelFfbGate();
    if (document.hidden) {
      // Background suspension applies in every mode, including multiplayer
      // where the simulation and race clock keep running.
      suspendPausedMedia();
    } else if (mpMode) {
      // Multiplayer never sets gamePaused; resume the contexts suspended on
      // hide without pausing simulation.
      resumePausedMedia();
    } else if (!gamePaused) {
      // If the browser still holds the context suspended, the next gesture
      // must resume it.
      armAudioGesture();
    }
  });
  window.addEventListener("pagehide", () => {
    audio?.dispose();
    remoteAudio?.dispose();
  });
  audioButton.addEventListener("click", toggleAudio);

  let driver: DriveViewer = viewer;
  if (params.get("physics") !== "main" && window.crossOriginIsolated) {
    try {
      status.textContent = "starting physics worker";
      const sab = new SharedArrayBuffer(SAB_TOTAL_SIZE);
      initializeSab(sab);
      validateSab(sab);
      ffbSab = sab;
      const client = await PhysicsClient.create(
        sab,
        trackPack.bytes,
        carPack.bytes,
        aiSlotPacks,
        aiPace,
      );
      physics = client;
      client.setRemoteContactMode(contactMode);
      if (params.get("contact") !== null) {
        // Hidden integration hook for tests: feed remote proxies without a
        // relay, and read worker diagnostics. Not present for normal sessions.
        window.__driveContactProxy = {
          mode: contactMode,
          push: (updates) => client.updateRemoteProxies(updates),
          diagnostics: () => client.diagnostics,
        };
      }
      client.onAiFrame = (slot, frame, race) => {
        if (aiIgnoreFrames) {
          return;
        }
        const tick =
          frame.length > SNAPSHOT_STATE.tick
            ? Math.round(frame[SNAPSHOT_STATE.tick])
            : Number.NaN;
        if (raceDirector) {
          raceDirector.updateAi(slot, race);
        }
        if (!Number.isFinite(tick) || tick < 0) {
          return;
        }
        const nowMs = performance.now();
        if (aiDebugHistory) {
          pushBounded(
            aiDebugHistory.raw,
            sampleRawAiFrame(slot, frame, nowMs, tick),
            aiDebugHistory.limit,
          );
        }
        let buffer = aiBuffers.get(slot);
        if (!buffer) {
          buffer = new RemoteStateBuffer(AI_INTERPOLATION_MS);
          aiBuffers.set(slot, buffer);
          // A fresh slot must not inherit a stale smoothed pose.
          aiSmoothedFrames.delete(slot);
        }
        if (aiRenderMode === "raw") {
          // Keep only the newest raw frame per slot; the raw diagnostic draws
          // it directly without touching the interpolation buffer.
          aiRawFrames.set(slot, Float32Array.from(frame));
        }
        buffer.push(tick, tick, frame, nowMs);
      };
      client.onContact = (contact) => handleContact(contact, viewer);
      playerState = new PlayerStateBuffer();
      physicsWorker = true;
      // The worker may have been created while already paused (for example
      // hidden or menu before PhysicsClient.create resolved).
      void reconcileWorkerPause();
      workerAssists = {
        tc: initial.tractionControl,
        tcStrength: initial.tractionStrength,
        abs: initial.absControl,
        esc: initial.stabilityControl,
        escStrength: initial.stabilityStrength,
        steeringSensitivity: initial.steeringSensitivity,
      };
      client.applySetup(viewer.car_setup());
      client.setAssists(workerAssists);
      if (storedTuning?.physics) {
        await client.applyPhysicsTuning(JSON.stringify(storedTuning.physics));
      }
      client.onFatalError = (message) => {
        console.warn("physics worker failed", message);
      };
      window.addEventListener("pagehide", () => {
        stopRelayUpload();
        relay?.close();
        physics?.dispose();
      });
      driver = createDriveFacade(viewer, client);
      if (configuredRaceDirector) {
        raceDirector = configuredRaceDirector;
        raceLaps = configuredRaceLaps;
        localRace = true;
      }
    } catch (error) {
      console.warn("SAB physics unavailable; using main thread", error);
      physics?.dispose();
      physics = null;
      ffbSab = null;
      playerState = null;
      physicsWorker = false;
      driver = viewer;
    }
  }
  if (!localRace && configuredRaceDirector) {
    raceDirector = new RaceDirector({
      totalLaps: configuredRaceLaps,
      layoutLength: configuredRaceDirector.layoutLength,
      aiSlots: [],
    });
    raceLaps = configuredRaceLaps;
    localRace = true;
  }
  window.__driveViewer = driver;
  if (overlayTestMode) {
    // Test-only hook: exercise the real showRaceResults/overlay path without
    // waiting for a full race distance.
    window.__driveRaceOverlay = {
      showResults: () => {
        if (!raceDirector) {
          return false;
        }
        showRaceResults(raceDirector.view());
        return true;
      },
      finishAi: (slot: number) => {
        if (!raceDirector) {
          return false;
        }
        const car = raceDirector
          .view()
          .cars.find((entry) => entry.slot === slot);
        if (!car) {
          return false;
        }
        raceDirector.updateAi(slot, {
          available: true,
          lap: raceDirector.totalLaps + 1,
          sector: 1,
          progress: 1,
          distance_m: car.distanceM,
          wrong_way: false,
          started: true,
          current_lap_time: 0,
          last_lap_time: car.lastLapTime,
          best_lap_time: car.bestLapTime,
        });
        return true;
      },
      finishPlayer: () => {
        if (!raceDirector) {
          return false;
        }
        const car = raceDirector
          .view()
          .cars.find((entry) => entry.isPlayer);
        if (!car) {
          return false;
        }
        raceDirector.updatePlayer({
          available: true,
          lap: raceDirector.totalLaps + 1,
          sector: 1,
          progress: 1,
          distance_m: car.distanceM,
          wrong_way: false,
          started: true,
          current_lap_time: 0,
          last_lap_time: car.lastLapTime,
          best_lap_time: car.bestLapTime,
        });
        return true;
      },
      state: () =>
        raceOverlayContent.kind === "countdown"
          ? raceOverlayContent.step
          : raceOverlayContent.kind,
    };
  }

  // ---- T3e: Enter VR from the current Drive state -------------------------
  // The flat viewer boots alone. The first Enter VR attaches the external/XR
  // renderer in place; leaving VR keeps it attached and switches the
  // presentation back to the flat canvas.
  const enterVrButton = document.querySelector<HTMLButtonElement>("#enter-vr")!;
  let xrSession: any = null;
  let xrLayer: any = null;
  let xrRefSpace: any = null;
  let xrActive = false;
  // While the external/XR renderer is being built, keep the flat loop from
  // rendering: the build does GPU work the flat presentation must not overlap.
  // The viewer itself is now safe to query during the async build.
  let xrBuildInProgress = false;
  let xrFrameCount = 0;
  let xrRecenterPending = false;
  let xrOffsetUnsupported = false;
  // Snapshot the flat user's presentation so XR can force the cockpit view,
  // then restore it exactly when XR ends or fails.
  let xrPresentationRestore: {
    cameraMode: CameraMode;
  } | null = null;

  function saveXrPresentationState(): void {
    xrPresentationRestore = {
      cameraMode,
    };
  }

  function restoreXrPresentationState(): void {
    const restore = xrPresentationRestore;
    if (!restore) {
      return;
    }
    xrPresentationRestore = null;
    setCameraMode(restore.cameraMode);
  }

  function setEnterVrAvailability(supported: boolean) {
    enterVrButton.hidden = !supported;
    enterVrButton.disabled = !supported;
    enterVrButton.textContent = supported ? "Enter VR" : "VR unavailable";
  }

  async function refreshEnterVrAvailability(): Promise<void> {
    const xr = (navigator as any).xr;
    if (
      !xr ||
      typeof xr.isSessionSupported !== "function" ||
      !xrCanvas ||
      !xrGl
    ) {
      setEnterVrAvailability(false);
      return;
    }
    try {
      const supported = await xr.isSessionSupported("immersive-vr");
      setEnterVrAvailability(supported);
    } catch (error) {
      console.warn("VR support check failed", error);
      setEnterVrAvailability(false);
    }
  }

  type DialTextureUpload = {
    kind: "speedometer" | "rpm" | "gear";
    width: number;
    height: number;
    rgba: Uint8Array;
  };
  // Page-owned textures are not part of the backend's XR sync, so keep them to
  // re-upload after the external renderer is attached.
  const dialTextureUploads: DialTextureUpload[] = [];

  function applyDialTexture(target: DriveViewer, upload: DialTextureUpload): void {
    if (upload.kind === "speedometer") {
      target.set_speedometer_texture(upload.width, upload.height, upload.rgba);
    } else if (upload.kind === "rpm") {
      target.set_rpm_texture(upload.width, upload.height, upload.rgba);
    } else {
      target.set_gear_texture(upload.width, upload.height, upload.rgba);
    }
  }

  function reapplyExternalState(): void {
    for (const upload of dialTextureUploads) {
      applyDialTexture(viewer, upload);
    }
    configureRaceOverlayAnchor(viewer);
    uploadRaceOverlayTexture();
  }

  function setFlatRenderPaused(paused: boolean): void {
    const target = viewer as DriveViewer & {
      set_render_paused?: (paused: boolean) => void;
    };
    target.set_render_paused?.(paused);
  }

  function pauseFlatPresentation(): void {
    setFlatRenderPaused(true);
    viewer.set_presentation("external");
    canvas.style.visibility = "hidden";
    console.log(`[vr] presentation ${viewer.presentation()}`);
  }

  function resumeFlatPresentation(): void {
    viewer.set_presentation("flat");
    setFlatRenderPaused(false);
    canvas.style.visibility = "";
    console.log(`[vr] presentation ${viewer.presentation()}`);
  }

  // Shift the XR reference space so the cockpit eye sits at the current headset
  // pose. The next frame's viewer pose is then near identity, which maps the
  // cockpit camera to the viewer without changing the scene-world transform.
  function applyPendingXrRecenter(frame: any): void {
    if (!xrRecenterPending || !xrActive || !xrSession || !xrRefSpace) {
      return;
    }
    if (typeof xrRefSpace.getOffsetReferenceSpace !== "function") {
      xrRecenterPending = false;
      if (!xrOffsetUnsupported) {
        xrOffsetUnsupported = true;
        console.warn(
          "[vr] recenter unavailable: getOffsetReferenceSpace is unsupported",
        );
      }
      return;
    }
    let pose: any = null;
    try {
      pose = frame.getViewerPose(xrRefSpace);
    } catch (error) {
      console.warn("[vr] recenter pose unavailable", error);
    }
    // XRViewerPose has no viewer transform; the per-view transforms carry the
    // headset pose. Use the first view (left eye) as the recenter anchor.
    const view =
      Array.isArray(pose?.views) && pose.views.length > 0 ? pose.views[0] : null;
    // getOffsetReferenceSpace takes the pose of the new origin relative to the
    // current reference-space origin, so the viewer's current pose is the
    // offset. Passing its inverse would move the origin the opposite way.
    const transform = view?.transform;
    if (!transform || !transform.matrix) {
      // Tracking may not be ready yet; retry on the next XR frame.
      return;
    }
    try {
      xrRefSpace = xrRefSpace.getOffsetReferenceSpace(transform);
      xrRecenterPending = false;
      xrOffsetUnsupported = false;
      console.log("[vr] recentered");
    } catch (error) {
      xrRecenterPending = false;
      console.warn("[vr] recenter failed", error);
    }
  }

  function requestXrRecenter(): boolean {
    if (!xrActive || !xrSession || !xrRefSpace) {
      return false;
    }
    if (typeof xrRefSpace.getOffsetReferenceSpace !== "function") {
      if (!xrOffsetUnsupported) {
        xrOffsetUnsupported = true;
        console.warn(
          "[vr] recenter unavailable: getOffsetReferenceSpace is unsupported",
        );
      }
      return false;
    }
    xrRecenterPending = true;
    return true;
  }

  void refreshEnterVrAvailability();

  function renderXrFrame(frame: any) {
    if (!xrLayer || !xrRefSpace) {
      return;
    }
    const pose = frame.getViewerPose(xrRefSpace);
    if (!pose || !Array.isArray(pose.views) || pose.views.length === 0) {
      return;
    }
    const views = pose.views;
    const count = Math.min(views.length, 2);
    const reference = JSON.parse(viewer.xr_reference());
    const worldToLocal = cockpitWorldToLocal(reference);
    const viewports = new Float32Array(count * 4);
    const projections = new Float32Array(count * 16);
    const viewMatrices = new Float32Array(count * 16);
    for (let index = 0; index < count; index += 1) {
      const view = views[index];
      const viewport = xrLayer.getViewport(view);
      viewports.set(
        [viewport.x, viewport.y, viewport.width, viewport.height],
        index * 4,
      );
      projections.set(view.projectionMatrix, index * 16);
      viewMatrices.set(
        mat4Multiply(view.transform.inverse.matrix, worldToLocal),
        index * 16,
      );
    }
    const width = xrLayer.framebufferWidth;
    const height = xrLayer.framebufferHeight;
    try {
      const state = viewer.render_xr(
        xrLayer.framebuffer,
        width,
        height,
        viewports,
        projections,
        viewMatrices,
      );
      if (xrFrameCount === 0) {
        console.log(`[vr] layer ${width}x${height} ${state}`);
      }
      xrFrameCount += 1;
    } catch (error) {
      console.error("[vr] render failed", error);
    }
  }

  function onXrEnd() {
    xrActive = false;
    xrBuildInProgress = false;
    xrSession = null;
    xrLayer = null;
    xrRefSpace = null;
    xrRecenterPending = false;
    xrOffsetUnsupported = false;
    void refreshEnterVrAvailability();
    status.textContent = "ready";
    status.className = "status ready";
    lastFrame = performance.now() / 1000;
    console.log("[vr] session ended");
    restoreXrPresentationState();
    resumeFlatPresentation();
    scheduleFlatFrame();
  }

  const xrFrame = (time: number, frame: any) => {
    if (!xrActive || !xrSession) {
      return;
    }
    let ok = true;
    try {
      applyPendingXrRecenter(frame);
      ok = stepDrive(time);
      if (ok) {
        renderXrFrame(frame);
      }
    } catch (error) {
      fail(error);
      ok = false;
    }
    if (ok && xrActive && xrSession) {
      xrSession.requestAnimationFrame(xrFrame);
    } else if (xrSession) {
      void xrSession.end().catch(() => {});
    }
  };

  async function enterVr() {
    if (xrActive) {
      return;
    }
    // Stop the flat loop before the first await so it does not render while
    // the external renderer builds; the viewer stays safe to query meanwhile.
    xrBuildInProgress = true;
    enterVrButton.disabled = true;
    showLoading("Preparing VR…");
    status.textContent = "entering VR";
    let session: any = null;
    try {
      const xr = (navigator as any).xr;
      if (!xr) {
        throw new Error("WebXR is unavailable");
      }
      if (!xrCanvas || !xrGl) {
        throw new Error("VR needs a WebGL2 context");
      }
      // Session first so the browser keeps the click's transient activation.
      // Build the external wgpu GL surface before the context is made
      // XR-compatible, matching the eager path; making it XR-compatible first
      // can stall adapter/surface creation.
      session = await xr.requestSession("immersive-vr", {
        requiredFeatures: ["local-floor"],
      });
      if (!viewer.has_external_renderer()) {
        const xrRenderer = await DriveViewer.prepare_xr(
          xrCanvas,
          xrSource.trackPackBytes,
          xrSource.slotCarPacks,
          xrSource.carBay,
          xrSource.tuningJson,
          xrSource.remoteSlots,
          xrSource.carPaint,
          xrSource.slotPaintable,
        );
        viewer.attach_xr(xrRenderer);
        reapplyExternalState();
      }
      if (typeof (xrGl as any).makeXRCompatible === "function") {
        await (xrGl as any).makeXRCompatible();
      }
      const Layer = (window as any).XRWebGLLayer;
      if (typeof Layer !== "function") {
        throw new Error("XRWebGLLayer is unavailable");
      }
      const layer = new Layer(session, xrGl, {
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
      xrSession = session;
      xrLayer = layer;
      xrRefSpace = refSpace;
      xrActive = true;
      xrFrameCount = 0;
      xrRecenterPending = true;
      xrOffsetUnsupported = false;
      lastFrame = performance.now() / 1000;
      saveXrPresentationState();
      setCameraMode("cockpit");
      pauseFlatPresentation();
      // The renderer is built; hand the loop over to XR before allowing the
      // flat path to run again.
      xrBuildInProgress = false;
      session.requestAnimationFrame(xrFrame);
      session.addEventListener("end", onXrEnd, { once: true });
      status.textContent = "VR";
      hideLoading();
      console.log(
        `[vr] started ${cockpitCarId} on ${info.asset.id}; cockpit only`,
      );
    } catch (error) {
      xrActive = false;
      xrSession = null;
      xrLayer = null;
      xrRefSpace = null;
      xrRecenterPending = false;
      xrOffsetUnsupported = false;
      if (session) {
        try {
          await session.end();
        } catch {
          // Ignore a failed cleanup.
        }
      }
      await refreshEnterVrAvailability();
      hideLoading();
      status.textContent = "ready";
      status.className = "status ready";
      xrBuildInProgress = false;
      restoreXrPresentationState();
      resumeFlatPresentation();
      scheduleFlatFrame();
      throw error;
    }
  }

  enterVrButton.addEventListener("click", () => {
    void enterVr().catch((error) => {
      const message = error instanceof Error ? error.message : String(error);
      status.textContent = `VR: ${message}`;
      status.className = "status error";
      console.error("[vr] enter failed", error);
    });
  });

  if (devMode || BUILD_CHANNEL === "dev") {
    window.__driveCockpit = {
      beginCockpitCalibration() {
        setCameraMode("cockpit");
        const current = viewer.cockpit_camera();
        console.log(
          `[cockpit] calibrating ${cockpitCarId} (first car: ${COCKPIT_FIRST_CAR_ID})`,
        );
        console.log(
          "[cockpit] adjust with __driveCockpit.setCockpitCamera({ eye:[x,y,z], target:[x,y,z], fovY:1 })",
        );
        console.log(`[cockpit] current ${current}`);
        return current;
      },
      endCockpitCalibration() {
        const current = viewer.cockpit_camera();
        console.log(`[cockpit] final ${cockpitCarId} ${current}`);
        return current;
      },
      cockpitCamera() {
        return viewer.cockpit_camera();
      },
      setCockpitCamera(shot: unknown) {
        const parsed = parseCockpitShot(shot);
        if (!parsed) {
          throw new Error(
            "setCockpitCamera expects { eye: [x, y, z], target: [x, y, z], fovY: number }",
          );
        }
        applyCockpitShot(viewer, parsed);
        saveCockpitShot(cockpitCarId, parsed);
        const line = JSON.stringify(parsed);
        console.log(`[cockpit] ${cockpitCarId} ${line}`);
        return line;
      },
      dialOffsets() {
        return viewer.cockpit_dial_offsets();
      },
      setDialOffset(source: string, x: number, y: number, z: number) {
        viewer.set_cockpit_dial_offset(source, x, y, z);
        const offsets = viewer.cockpit_dial_offsets();
        console.log(`[cockpit] dial ${source} ${x} ${y} ${z} ${offsets}`);
        return offsets;
      },
      recenter() {
        if (!requestXrRecenter()) {
          return xrActive ? "recenter unavailable" : "not in VR";
        }
        console.log("[vr] recenter requested");
        return "recenter requested";
      },
    };
  }

  if (spectatorSlot !== null) {
    // Follow an AI car and hide the local body; input stays locked neutral so
    // the player cannot steer the race from the spectator camera.
    driver.set_spectator_slot(spectatorSlot);
    setBodyVisible(false);
  }

  const packCalibration = JSON.parse(viewer.car_calibration());
  const hasCalibratedDash = Boolean(packCalibration && packCalibration.dash);
  if (!hasCalibratedDash) {
    const rpmOffset = cockpitRpmOffset(info.car.id);
    if (rpmOffset) {
      driver.set_cockpit_dial_offset("rpm", ...rpmOffset);
    }
  }

  if (mpMode) {
    status.textContent = "joining room";
    await setupMultiplayer(viewer, info);
  }

  if (physicsWorker) {
    // Opponent voices need AI frames from the worker; player audio is already
    // active even if the worker failed.
    createRemoteAudio();
  }

  window.addEventListener("keydown", (event) => {
    if (isEditableTarget(event.target) || event.defaultPrevented) {
      return;
    }
    const key = event.key.toLowerCase();
    if (key === "escape") {
      if (event.repeat) {
        return;
      }
      // Let Settings, Tuning, and the dev drawer close themselves first.
      if (isDevMenuOpen() || isOtherModalDialogOpen()) {
        return;
      }
      event.preventDefault();
      togglePauseMenu();
      return;
    }
    reconcileGamePause();
    if (key === "enter") {
      if (preraceShown && !gamePaused) {
        event.preventDefault();
        if (!event.repeat) {
          requestRaceReady();
        }
      }
      return;
    }
    if ([
      "w",
      "a",
      "s",
      "d",
      "r",
      "e",
      "q",
      "n",
      "z",
      " ",
      "arrowleft",
      "arrowright",
      "arrowup",
      "arrowdown",
    ].includes(key)) {
      event.preventDefault();
    }
    if (gamePaused) {
      return;
    }
    keys.add(key);
    if (!event.repeat) {
      if (key === "e") queuedShift = 1;
      if (key === "q") queuedShift = -1;
      if (key === "n") queuedNeutral = true;
      if (key === "z") queuedReverse = true;
    }
    if (key === "r") {
      if (xrActive) {
        if (event.shiftKey) {
          reset();
        } else {
          requestXrRecenter();
        }
      } else {
        reset();
      }
    }
    if (key === "c") {
      toggleCameraMode();
    }
  });
  window.addEventListener("keyup", (event) => {
    keys.delete(event.key.toLowerCase());
    if (isEditableTarget(event.target)) {
      return;
    }
  });
  window.addEventListener("blur", () => keys.clear());
  resetButton.addEventListener("click", reset);
  raceRestartButton.addEventListener("click", reset);
  raceReadyButton.addEventListener("click", requestRaceReady);
  raceReadyButton.addEventListener("touchend", (event) => {
    event.preventDefault();
    requestRaceReady();
  });
  raceQuitVoteButton.addEventListener("click", requestQuitVote);
  cameraButton.addEventListener("click", toggleCameraMode);
  bodyToggle.addEventListener("click", () => setBodyVisible(!bodyVisible));
  setCameraMode(loadCameraMode());
  setupCarSetupDialog(driver, info.car.id, info.asset.id);
  if (typeof (navigator as any).hid?.requestDevice === "function") {
    wheel = new WheelFfb(ffbSab ?? undefined);
    window.__wheelFfb = wheel;
    void wheel.reconnect();
  }
  window.addEventListener("pagehide", () => wheel?.stop());
  gamepadManager = new GamepadManager({
    storageKey: gamepadStorageKey(BUILD_CHANNEL === "dev"),
  });
  window.addEventListener("pagehide", () => gamepadManager?.destroy());
  let directWheelSteering = true;
  let appliedDirectSteering = false;
  function resolveActiveDrivingSource(): DrivingInputSource {
    return resolveDrivingInput(drivingInputPreference, {
      wheelHasSteering: wheel?.hasSteering === true,
      gamepadConnected: gamepadManager?.getState().connected === true,
    });
  }
  function syncDirectSteering(): void {
    activeDrivingSource = resolveActiveDrivingSource();
    const enabled =
      directWheelSteering &&
      wheel?.hasSteering === true &&
      activeDrivingSource === "wheel";
    if (enabled === appliedDirectSteering) {
      return;
    }
    appliedDirectSteering = enabled;
    (driver as unknown as { set_direct_steering?: (enabled: boolean) => void })
      .set_direct_steering?.(enabled);
  }
  const applyDrivingInputPreference = (
    preference: DrivingInputPreference,
  ): void => {
    drivingInputPreference = sanitizeDrivingInputPreference(preference);
    activeDrivingSource = resolveActiveDrivingSource();
    syncDirectSteering();
    syncWheelFfbGate();
  };
  const settings = setupAssistsDialog(driver, {
    category: selectedCategory,
    wheel: wheel ?? undefined,
    gamepad: gamepadManager ?? undefined,
    drivingInput: true,
    onDrivingInputChange: applyDrivingInputPreference,
    onChange: (next) => {
      autoGears = next.autoGears;
      autoClutch = next.autoClutch;
      directWheelSteering = next.directSteering;
      playerSteeringRate = next.steeringRate;
      syncDirectSteering();
    },
    onRenderScale: (scale) => {
      renderScale = scale;
      if (resizeCanvas()) {
        viewer.resize(canvas.width, canvas.height);
      }
    },
  });
  setupAiAudioControl();
  await Promise.all([
    loadDialTexture("speedometer.png", (width, height, rgba) => {
      const upload: DialTextureUpload = {
        kind: "speedometer",
        width,
        height,
        rgba,
      };
      dialTextureUploads.push(upload);
      applyDialTexture(viewer, upload);
    }),
    loadDialTexture("rpms.png", (width, height, rgba) => {
      const upload: DialTextureUpload = { kind: "rpm", width, height, rgba };
      dialTextureUploads.push(upload);
      applyDialTexture(viewer, upload);
    }),
    loadDialTexture("7seg.png", (width, height, rgba) => {
      const upload: DialTextureUpload = { kind: "gear", width, height, rgba };
      dialTextureUploads.push(upload);
      applyDialTexture(viewer, upload);
    }),
  ]);
  if (devMode && settings) {
    setupDevMenu(driver, {
      carId: info.car.id,
      settings,
      getCameraMode: () => cameraMode,
      setCameraMode,
      getBodyVisible: () => bodyVisible,
      setBodyVisible,
      getAudioState,
      toggleAudio,
      toggleAudioMute,
      onCarSetup: syncCarSetup,
      restartPhysics: async (tuning) => {
        if (physics) {
          await physics.applyPhysicsTuning(JSON.stringify(tuning));
        } else {
          viewer.apply_physics_tuning(JSON.stringify(tuning));
        }
      },
      restartAudio: async (tuning) => {
        if (!audio) {
          return;
        }
        audio.applyTuning(tuning);
        await audio.restart();
        // The player context was recreated, so remote voices must reattach.
        createRemoteAudio();
        updateAudioButton();
      },
      reloadGpu: () => window.location.reload(),
      applyAudio: (tuning) => {
        audio?.applyTuning(tuning);
        updateAudioButton();
      },
    });
  }
  setupTouchControls(keys);

  const observer = new ResizeObserver(() => {
    if (resizeCanvas()) {
      viewer.resize(canvas.width, canvas.height);
    }
  });
  observer.observe(canvas);

  if (soloMode) {
    racePanel.hidden = true;
    raceResults.hidden = true;
    raceCountdown.hidden = true;
  }

  if (localRace) {
    await prepareLocalRace();
  }

  status.textContent = "ready";
  status.className = "status ready";
  window.__driveViewerReady = true;

  const stepDrive = (nowMs: number): boolean => {
    const gamepadPoll = gamepadManager?.poll() ?? null;
    const padSample = gamepadPoll?.sample ?? null;
    syncDirectSteering();
    syncWheelFfbGate();
    const now = nowMs / 1000;
    const delta = Math.min(Math.max(now - lastFrame, 0), 0.05);
    lastFrame = now;

    reconcileGamePause();
    const otherDialogOpen = isOtherModalDialogOpen();
    const captureActive = gamepadManager?.isCaptureActive() ?? false;
    let menuOpen = appMenuController?.isOpen() === true;
    if (padSample?.pause && !otherDialogOpen && !captureActive) {
      togglePauseMenu();
      reconcileGamePause();
      menuOpen = appMenuController?.isOpen() === true;
    }
    if (gamePaused) {
      suspendPausedMedia();
      shiftTimer = Math.max(0, shiftTimer - delta);
      steer = 0;
      previousForward = false;
      previousReverse = false;
      previousPadThrottle = 0;
      previousPadBrake = 0;
      previousWheelThrottle = 0;
      syncPausedWheelButtons();
      writeNeutralWorkerInput();
      raceDirector?.pause(performance.now());
      if (
        physics &&
        physicsWorker &&
        workerPauseApplied !== (workerRaceHold || gamePaused)
      ) {
        void reconcileWorkerPause();
      }
      frames += 1;
      accumulated += delta;
      recordFrame(delta * 1000);
      if (accumulated >= 0.5) {
        fpsLabel.textContent = (frames / accumulated).toFixed(1);
        frames = 0;
        accumulated = 0;
      }
      return true;
    }
    raceDirector?.resume(performance.now());
    shiftTimer = Math.max(0, shiftTimer - delta);

    const useGamepad =
      Boolean(padSample?.connected) &&
      !otherDialogOpen &&
      !captureActive &&
      !menuOpen;
    const pad: GamepadSample | null =
      useGamepad && padSample ? padSample : null;

    // Non-driving gamepad actions stay available regardless of which device
    // owns the driving controls.
    if (pad?.reset) {
      reset();
      return true;
    }
    if (pad?.camera) {
      toggleCameraMode();
    }

    // Advance every wheel button edge each frame so a button pressed while the
    // wheel is inactive cannot fire later when the wheel becomes active.
    const wheelShiftUp = wheelButtonPressed("shiftUp");
    const wheelGearUp = wheelButtonPressed("gearUp");
    const wheelShiftDown = wheelButtonPressed("shiftDown");
    const wheelGearDown = wheelButtonPressed("gearDown");
    const wheelNeutral = wheelButtonPressed("neutral");
    const wheelReverse = wheelButtonPressed("reverse");
    const wheelReady = wheelButtonPressed("ready");
    if (wheelReady || pad?.ready) {
      requestRaceReady();
    }

    const source = activeDrivingSource;
    const rawPadThrottle = pad ? pad.throttle : 0;
    const rawPadBrake = pad ? pad.brake : 0;
    const rawWheelThrottle = wheelChannel("throttle");
    const rawWheelBrake = wheelChannel("brake");
    const padThrottleActive = rawPadThrottle > 0.05;
    const padThrottlePressed =
      padThrottleActive && previousPadThrottle <= 0.05;
    const padBrakeActive = rawPadBrake > 0.05;
    const padBrakePressed = padBrakeActive && previousPadBrake <= 0.05;
    const wheelThrottlePressed =
      rawWheelThrottle > 0.05 && previousWheelThrottle <= 0.05;
    const keyboard = source === "keyboard";
    const forwardKey =
      keyboard && (keys.has("w") || keys.has("arrowup"));
    const reverseKey =
      keyboard && (keys.has("s") || keys.has("arrowdown"));
    const forwardPressed = forwardKey && !previousForward;
    const reversePressed = reverseKey && !previousReverse;

    if (source === "wheel") {
      steer = wheel?.hasSteering === true ? wheel.steering : 0;
    } else if (source === "gamepad") {
      steer = pad ? pad.steer : 0;
    } else {
      const steerLeft = keys.has("a") || keys.has("arrowleft");
      const steerRight = keys.has("d") || keys.has("arrowright");
      const targetSteer = (steerLeft ? 1 : 0) - (steerRight ? 1 : 0);
      steer = rateLimitSteering(steer, targetSteer, playerSteeringRate, delta);
    }

    const stopped = Math.abs(lastSpeedMps) < STOP_SPEED_MPS;
    const gearBefore = gear;
    if (autoGears && stopped && gear === 0) {
      if (source === "keyboard") {
        if (forwardPressed && !reverseKey) {
          gear = 1;
        } else if (reversePressed && !forwardKey) {
          gear = -1;
        }
      } else if (source === "gamepad") {
        if (padThrottlePressed && !padBrakeActive) {
          gear = 1;
        } else if (padBrakePressed && !padThrottleActive) {
          gear = -1;
        }
      } else if (source === "wheel") {
        if (wheelThrottlePressed && rawWheelBrake < 0.05) {
          gear = 1;
        }
      }
    }
    previousForward = forwardKey;
    previousReverse = reverseKey;
    previousPadThrottle = rawPadThrottle;
    previousPadBrake = rawPadBrake;
    previousWheelThrottle = rawWheelThrottle;

    let throttle = 0;
    let brake = 0;
    if (source === "keyboard") {
      if (forwardKey && reverseKey) {
        brake = 1;
      } else if (forwardKey) {
        if (gear < 0) {
          brake = 1;
          if (autoGears && stopped && forwardPressed) {
            gear = 1;
          }
        } else {
          throttle = 1;
        }
      } else if (reverseKey) {
        if (gear > 0) {
          brake = 1;
          if (autoGears && stopped && reversePressed) {
            gear = -1;
          }
        } else if (gear < 0) {
          throttle = 1;
        }
      }
    } else if (source === "wheel") {
      throttle = rawWheelThrottle;
      brake = rawWheelBrake;
    } else if (source === "gamepad") {
      if (!autoGears) {
        // Manual gears keep fixed pedal identities: RT is always throttle (so
        // R + RT drives backward) and LT is always brake.
        throttle = rawPadThrottle;
        brake = rawPadBrake;
      } else if (padThrottleActive && padBrakeActive) {
        brake = 1;
      } else if (padThrottleActive) {
        if (gear < 0) {
          brake = rawPadThrottle;
          if (stopped && padThrottlePressed) {
            gear = 1;
          }
        } else {
          throttle = rawPadThrottle;
        }
      } else if (padBrakeActive) {
        if (gear > 0) {
          brake = rawPadBrake;
          if (stopped && padBrakePressed) {
            gear = -1;
          }
        } else if (gear < 0) {
          throttle = rawPadBrake;
        }
      }
    }

    let handbrake = 0;
    if (source === "keyboard") {
      handbrake = keys.has(" ") ? 1 : 0;
    } else if (source === "wheel") {
      handbrake = wheelChannel("handbrake");
    } else if (source === "gamepad") {
      handbrake = pad ? pad.handbrake : 0;
    }

    const keyShiftUp = keyboard && queuedShift > 0;
    const keyShiftDown = keyboard && queuedShift < 0;
    const keyNeutral = keyboard && queuedNeutral;
    const keyReverse = keyboard && queuedReverse;
    queuedShift = 0;
    queuedNeutral = false;
    queuedReverse = false;

    const shiftUp =
      (source === "wheel" && wheelShiftUp) ||
      (source === "gamepad" && Boolean(pad?.shiftUp));
    const gearUp = source === "wheel" && wheelGearUp;
    const shiftDown =
      (source === "wheel" && wheelShiftDown) ||
      (source === "gamepad" && Boolean(pad?.shiftDown));
    const gearDown = source === "wheel" && wheelGearDown;
    const neutral =
      (source === "wheel" && wheelNeutral) ||
      (source === "gamepad" && Boolean(pad?.neutral));
    const reverse =
      (source === "wheel" && wheelReverse) ||
      (source === "gamepad" && Boolean(pad?.reverse));
    let manualGear = false;

    if (neutral || keyNeutral) {
      gear = 0;
      manualGear = true;
    }
    if ((reverse || keyReverse) && stopped) {
      gear = -1;
      manualGear = true;
    }
    if (source === "wheel") {
      let numberedGear = 0;
      for (let index = 1; index <= 8; index += 1) {
        if (index <= maxGear && wheelChannel(`gear${index}`) > 0.5) {
          numberedGear = index;
          break;
        }
      }
      if (numberedGear > 0) {
        if (gear !== numberedGear) {
          gear = numberedGear;
        }
        heldNumberedGear = numberedGear;
        manualGear = true;
      } else if (heldNumberedGear > 0) {
        heldNumberedGear = 0;
        gear = 0;
        manualGear = true;
      }
    } else {
      heldNumberedGear = 0;
    }
    if (shiftUp || gearUp || keyShiftUp) {
      if (!autoGears) {
        // Manual sequential pattern: R -> N -> 1 -> ... -> maxGear.
        if (gear < 0) {
          gear = 0;
        } else if (gear === 0) {
          gear = 1;
        } else if (gear < maxGear) {
          gear += 1;
        }
      } else if (gear > 0 && gear < maxGear) {
        gear += 1;
      } else if (gear <= 0) {
        gear = 1;
      }
      manualGear = true;
    }
    if (shiftDown || gearDown || keyShiftDown) {
      if (!autoGears) {
        // Manual sequential pattern: maxGear -> ... -> 1 -> N -> R, with N -> R
        // only from rest on a fresh shift-down edge.
        if (gear > 1) {
          gear -= 1;
        } else if (gear === 1) {
          gear = 0;
        } else if (gear === 0 && stopped) {
          gear = -1;
        }
      } else if (gear > 1) {
        gear -= 1;
      } else if (gear > -1) {
        gear = 0;
      }
      manualGear = true;
    }
    if (manualGear) {
      wheelGearUntil = now + 1.5;
    }
    const manualGearHold = now < wheelGearUntil;

    if (autoGears && stopped && throttle === 0 && gear !== 0 && !manualGearHold) {
      gear = 0;
      autoShiftCooldown = 0;
    }
    if (autoGears && !manualGearHold && shiftTimer <= 0 && gear === gearBefore) {
      updateAutoGear(delta, throttle, brake);
    }
    if (gear !== gearBefore) {
      shiftTimer = 0.2;
      autoShiftCooldown = Math.max(autoShiftCooldown, 0.35);
    }

    const manualClutch =
      source === "keyboard"
        ? keys.has("shift")
          ? 1
          : 0
        : source === "wheel"
          ? wheelChannel("clutch")
          : pad
            ? pad.clutch
            : 0;
    let clutch = manualClutch;
    if (autoClutch) {
      if (shiftTimer > 0) {
        clutch = 1;
      } else if (stopped && throttle < 0.02) {
        clutch = 1;
      } else {
        clutch = 0;
      }
    }
    clutch = Math.min(1, Math.max(0, clutch));

    if (inputLocked) {
      steer = 0;
      throttle = 0;
      brake = 0;
      clutch = 1;
      gear = 1;
      handbrake = 0;
    }

    try {
      if (physicsWorker && physics && playerState) {
        physics.writeInput({
          steering: steer,
          throttle,
          brake,
          clutch,
          gear,
          handbrake,
          buttons: 0,
        });
        const renderNow = performance.now();
        const snapshot = physics.reader.readLatest();
        if (snapshot) {
          playerState.push(snapshot, renderNow);
        }
        const remoteState = playerState.frame(renderNow);
        if (remoteState) {
          renderRemotePlayers(renderNow, remoteState, delta);
          renderAiFrames(renderNow, remoteState);
          viewer.render_remote(remoteState);
          const telemetry = JSON.parse(driver.telemetry());
          lastSpeedMps = telemetry.speedMps;
          lastRpm = telemetry.rpm;
          const limiterActive =
            telemetry.revLimiterActive === true ||
            revLimiterCue(telemetry.rpm, redlineRpm, throttle);
          audio?.update(
            delta,
            throttle,
            brake,
            gear,
            telemetry.rpm,
            telemetry.speedMps,
            telemetry.wheels,
            limiterActive,
          );
          if (activeDrivingSource === "wheel") {
            wheel?.updateTelemetry(telemetry);
          }
          updateHud(telemetry);
        }
      } else {
        driver.update_with_clutch(now, throttle, brake, steer, gear, clutch, handbrake);
        const telemetry = JSON.parse(driver.telemetry());
        lastSpeedMps = telemetry.speedMps;
        lastRpm = telemetry.rpm;
        const limiterActive =
          telemetry.revLimiterActive === true ||
          revLimiterCue(telemetry.rpm, redlineRpm, throttle);
        audio?.update(
          delta,
          throttle,
          brake,
          gear,
          telemetry.rpm,
          telemetry.speedMps,
          telemetry.wheels,
          limiterActive,
        );
        if (activeDrivingSource === "wheel") {
          wheel?.updateTelemetry(telemetry);
        }
        updateHud(telemetry);
      }

      frames += 1;
      accumulated += delta;
      recordFrame(delta * 1000);
      if (accumulated >= 0.5) {
        fpsLabel.textContent = (frames / accumulated).toFixed(1);
        frames = 0;
        accumulated = 0;
      }
      return true;
    } catch (error) {
      fail(error);
      return false;
    }
  };
  let flatLoopScheduled = false;
  const scheduleFlatFrame = () => {
    if (xrBuildInProgress || flatLoopScheduled) {
      return;
    }
    flatLoopScheduled = true;
    requestAnimationFrame(frame);
  };
  const frame = (nowMs: number) => {
    flatLoopScheduled = false;
    if (xrBuildInProgress || xrActive) {
      return;
    }
    if (stepDrive(nowMs)) {
      scheduleFlatFrame();
    }
  };

  scheduleFlatFrame();
  requestAnimationFrame(hideLoading);
}

function fail(error: unknown) {
  wheel?.stop();
  showLoadingFailure(error);
  const message = error instanceof Error ? error.message : String(error);
  window.__driveViewerError = message;
  status.textContent = message;
  status.className = "status error";
  console.error(error);
}

boot().catch(fail);
