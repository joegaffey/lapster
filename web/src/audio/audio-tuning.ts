// Pure audio tuning defaults. Keep this module free of generated imports
// (`version.generated.ts`) so node unit tests can import it without a build.

import {
  DEFAULT_SURFACE_TUNING,
  type SurfaceTuning,
} from "./surface-audio.ts";

export interface AudioTuning extends SurfaceTuning {
  masterGain: number;
  transmissionMix: number;
  rpmTau: number;
  loadAttack: number;
  loadRelease: number;
  maxRpmSlew: number;
  maxAudioRpm: number;
}

export const DEFAULT_AUDIO_TUNING: AudioTuning = {
  ...DEFAULT_SURFACE_TUNING,
  masterGain: 0.45,
  transmissionMix: 0,
  rpmTau: 0.06,
  loadAttack: 0.04,
  loadRelease: 0.32,
  maxRpmSlew: 12_000,
  maxAudioRpm: 9_000,
};
