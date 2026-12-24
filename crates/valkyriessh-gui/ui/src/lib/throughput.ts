// Live transfer throughput (issue 293 AC4): a moving bytes/sec over recent
// `transfer-progress` ticks. Pure helpers so the strip can show a rate and the
// tests can pin it without runtime clocks. Malformed or insufficient input
// always degrades to "no signal" — a rate we cannot compute is never shown.

/** One observed tick: wall time (ms) and bytes completed so far. */
export interface RateSample {
  tsMs: number;
  bytesDone: number;
}

/** The window of recent ticks the rolling rate averages over. */
export const RATE_WINDOW_MS = 5000;

/** Cap on kept samples so a long transfer never grows the buffer unbounded. */
export const RATE_SAMPLE_CAP = 8;

/** Moving bytes/sec across the window ending at the newest sample, or undefined
 *  when there is not enough signal: fewer than two usable samples in the
 *  window, no elapsed time between them, or a byte count that went backwards
 *  (a restarted transfer). */
export function rollingRate(
  samples: RateSample[] | null | undefined,
  windowMs: number = RATE_WINDOW_MS,
): number | undefined {
  if (!Array.isArray(samples)) return undefined;
  const valid = samples.filter(
    (s) => s != null && Number.isFinite(s.tsMs) && Number.isFinite(s.bytesDone),
  );
  if (valid.length < 2) return undefined;
  const sorted = [...valid].sort((a, b) => a.tsMs - b.tsMs);
  const newest = sorted[sorted.length - 1];
  const cutoff = newest.tsMs - windowMs;
  const oldest = sorted.find((s) => s.tsMs >= cutoff);
  if (oldest == null || oldest === newest) return undefined;
  const dtMs = newest.tsMs - oldest.tsMs;
  if (dtMs <= 0) return undefined;
  const deltaBytes = newest.bytesDone - oldest.bytesDone;
  if (deltaBytes < 0) return undefined;
  const rate = (deltaBytes * 1000) / dtMs;
  return Number.isFinite(rate) ? rate : undefined;
}

/** Human-readable rate ("950 KiB/s", "1.5 MiB/s"); null when there is no usable rate. */
export function formatRate(bytesPerSec: number | null | undefined): string | null {
  if (bytesPerSec == null || !Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return null;
  const units = ["B", "KiB", "MiB", "GiB", "TiB"] as const;
  let value = bytesPerSec;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i += 1;
  }
  const rounded = Math.round(value * 10) / 10;
  return `${rounded} ${units[i]}/s`;
}
