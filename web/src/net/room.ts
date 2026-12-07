import type { CarCategory } from "../assets/types.ts";
import {
  DEFAULT_RACE_LAPS,
  DEFAULT_ROOM_MODE,
  MAX_RACE_LAPS,
  MIN_RACE_LAPS,
  type RoomMode,
} from "./protocol.ts";

const NAME_STORAGE_KEY = "lapster.net.name.v1";
const PASSWORD_STORAGE_KEY = "lapster.net.password.v1";
const RELAY_STORAGE_KEY = "lapster.net.relay.v1";
const ROOM_ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/** Normalises a room mode; anything other than `race` is free drive. */
export function normalizeRoomMode(
  value: string | null | undefined,
): RoomMode {
  return value?.trim().toLowerCase() === "race" ? "race" : DEFAULT_ROOM_MODE;
}

/**
 * Parses a laps value from a URL or form field. Missing or non-numeric values
 * fall back to the default; numbers are truncated and clamped to the room
 * range so a shared link can never request an invalid race length.
 */
export function normalizeRaceLaps(
  value: string | number | null | undefined,
  fallback: number = DEFAULT_RACE_LAPS,
): number {
  const raw =
    typeof value === "number" ? String(value) : (value?.trim() ?? "");
  if (raw === "") {
    return fallback;
  }
  const parsed = Number(raw);
  if (!Number.isFinite(parsed)) {
    return fallback;
  }
  const laps = Math.trunc(parsed);
  if (laps < MIN_RACE_LAPS) {
    return MIN_RACE_LAPS;
  }
  if (laps > MAX_RACE_LAPS) {
    return MAX_RACE_LAPS;
  }
  return laps;
}

export function makeRoomCode(length = 6): string {
  const bytes = new Uint8Array(length);
  if (globalThis.crypto?.getRandomValues) {
    globalThis.crypto.getRandomValues(bytes);
  } else {
    for (let index = 0; index < bytes.length; index += 1) {
      bytes[index] = Math.floor(Math.random() * 256);
    }
  }
  return Array.from(bytes, (value) => ROOM_ALPHABET[value % ROOM_ALPHABET.length]).join("");
}

export function normalizeRoomCode(value: string | null | undefined): string | null {
  const code = value?.trim().toUpperCase() ?? "";
  if (!code || code.length > 32 || !/^[A-Z0-9_-]+$/.test(code)) {
    return null;
  }
  return code;
}

export function loadPlayerName(): string {
  try {
    return localStorage.getItem(NAME_STORAGE_KEY)?.trim() || "";
  } catch {
    return "";
  }
}

export function savePlayerName(name: string): void {
  try {
    localStorage.setItem(NAME_STORAGE_KEY, name.trim());
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

export function loadRoomPassword(): string {
  try {
    return sessionStorage.getItem(PASSWORD_STORAGE_KEY) ?? "";
  } catch {
    return "";
  }
}

export function saveRoomPassword(password: string): void {
  try {
    if (password) {
      sessionStorage.setItem(PASSWORD_STORAGE_KEY, password);
    } else {
      sessionStorage.removeItem(PASSWORD_STORAGE_KEY);
    }
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
}

export function normalizeRelayUrl(
  value: string | null | undefined,
  baseHref: string | undefined = globalThis.location?.href,
): string | null {
  const raw = value?.trim() ?? "";
  if (!raw) {
    return null;
  }
  try {
    const url = new URL(raw, baseHref ?? "http://127.0.0.1/");
    if (url.protocol === "http:") {
      url.protocol = "ws:";
    } else if (url.protocol === "https:") {
      url.protocol = "wss:";
    }
    if (url.protocol !== "ws:" && url.protocol !== "wss:") {
      return null;
    }
    return url.toString();
  } catch {
    return null;
  }
}

export function loadRelayUrl(): string | null {
  try {
    return normalizeRelayUrl(localStorage.getItem(RELAY_STORAGE_KEY));
  } catch {
    return null;
  }
}

export function saveRelayUrl(value: string | null | undefined): string | null {
  const relay = normalizeRelayUrl(value);
  try {
    if (relay) {
      localStorage.setItem(RELAY_STORAGE_KEY, relay);
    } else {
      localStorage.removeItem(RELAY_STORAGE_KEY);
    }
  } catch {
    // Storage may be unavailable in private or embedded contexts.
  }
  return relay;
}

export function lobbyInviteUrl(
  baseHref: string,
  room: string,
  car: string,
  track: string,
  relayUrl?: string | null,
  category?: CarCategory | null,
  laps?: number | null,
  mode?: RoomMode | null,
): string {
  const url = new URL(baseHref);
  url.search = "";
  url.hash = "";
  url.searchParams.set("room", room);
  url.searchParams.set("car", car);
  url.searchParams.set("track", track);
  if (category) {
    url.searchParams.set("category", category);
  }
  if (typeof laps === "number" && Number.isFinite(laps)) {
    url.searchParams.set("laps", String(normalizeRaceLaps(laps)));
  }
  if (mode) {
    url.searchParams.set("mode", normalizeRoomMode(mode));
  }
  if (relayUrl) {
    url.searchParams.set("ws", relayUrl);
  }
  return url.toString();
}

export function driveRoomUrl(
  baseHref: string,
  room: string,
  car: string,
  track: string,
  relayUrl?: string | null,
  category?: CarCategory | null,
  laps?: number | null,
  mode?: RoomMode | null,
): string {
  const url = new URL(baseHref);
  url.search = "";
  url.hash = "";
  url.searchParams.set("mp", "1");
  url.searchParams.set("room", room);
  url.searchParams.set("car", car);
  url.searchParams.set("track", track);
  if (category) {
    url.searchParams.set("category", category);
  }
  if (typeof laps === "number" && Number.isFinite(laps)) {
    url.searchParams.set("laps", String(normalizeRaceLaps(laps)));
  }
  if (mode) {
    url.searchParams.set("mode", normalizeRoomMode(mode));
  }
  if (relayUrl) {
    url.searchParams.set("ws", relayUrl);
  }
  return url.toString();
}
