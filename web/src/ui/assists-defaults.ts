import type { CarCategory } from "../assets/types.ts";

export const ASSIST_FIELDS = [
  "tc",
  "tcStrength",
  "abs",
  "esc",
  "escStrength",
  "autoGears",
  "autoClutch",
  "steeringSensitivity",
] as const;

export type AssistProfile = {
  tc: boolean;
  tcStrength: number;
  abs: boolean;
  esc: boolean;
  escStrength: number;
  autoGears: boolean;
  autoClutch: boolean;
  steeringSensitivity: number;
};

export const DEFAULT_ASSIST_CATEGORY: CarCategory = "road";

export const DEFAULT_ASSIST_PROFILE: AssistProfile = {
  tc: true,
  tcStrength: 0.5,
  abs: true,
  esc: true,
  escStrength: 0.5,
  autoGears: true,
  autoClutch: true,
  steeringSensitivity: 1,
};

export function assistStorageKey(
  category: CarCategory = DEFAULT_ASSIST_CATEGORY,
): string {
  return `lapster.assists.${category}.v1`;
}

export function globalSettingsForStorage<T extends AssistProfile>(settings: T): T {
  return { ...settings, ...DEFAULT_ASSIST_PROFILE };
}

function clamp(value: number, min: number, max: number, fallback: number): number {
  return Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback;
}

function parseAssistProfile(value: unknown): Partial<AssistProfile> | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const profile: Partial<AssistProfile> = {};
  if (typeof raw.tc === "boolean") profile.tc = raw.tc;
  if (typeof raw.abs === "boolean") profile.abs = raw.abs;
  if (typeof raw.esc === "boolean") profile.esc = raw.esc;
  if (typeof raw.autoGears === "boolean") profile.autoGears = raw.autoGears;
  if (typeof raw.autoClutch === "boolean") profile.autoClutch = raw.autoClutch;
  if (typeof raw.tcStrength === "number") {
    profile.tcStrength = clamp(raw.tcStrength, 0, 1, 0.5);
  }
  if (typeof raw.escStrength === "number") {
    profile.escStrength = clamp(raw.escStrength, 0, 1, 0.5);
  }
  if (typeof raw.steeringSensitivity === "number") {
    profile.steeringSensitivity = clamp(raw.steeringSensitivity, 0.25, 2, 1);
  }
  return Object.keys(profile).length > 0 ? profile : null;
}

export function defaultAssistProfile(
  category: CarCategory = DEFAULT_ASSIST_CATEGORY,
): AssistProfile {
  const base = { ...DEFAULT_ASSIST_PROFILE };
  return category === "drift"
    ? {
        ...base,
        tc: false,
        abs: true,
        esc: false,
        autoGears: false,
        autoClutch: false,
      }
    : base;
}

export function resolveAssistProfile(
  base: AssistProfile,
  category: CarCategory = DEFAULT_ASSIST_CATEGORY,
  stored: unknown = null,
): AssistProfile {
  const profile = parseAssistProfile(stored);
  return { ...base, ...defaultAssistProfile(category), ...(profile ?? {}) };
}
