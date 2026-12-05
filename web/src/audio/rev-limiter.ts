// Pure helper: decides whether the sample engine should stutter because the
// rev limiter is cutting fuel. Used when the limiter telemetry is unavailable
// (worker physics path) or simply not set.
export function revLimiterCue(
  rpm: number,
  redlineRpm: number,
  throttle: number,
): boolean {
  if (!Number.isFinite(redlineRpm) || redlineRpm <= 0) return false;
  if (!Number.isFinite(rpm)) return false;
  if (!(throttle > 0.05)) return false;
  return rpm >= redlineRpm - 200;
}
