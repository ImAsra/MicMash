export const signalIntervalMs = 250
export function meterLevel(peak?: number | null) {
  return peak == null || !Number.isFinite(peak) ? -80 : Math.max(-80, Math.min(0, peak))
}
