// Durable transfer-history panel shaping (issue 293). Pure helpers so the view
// only renders: the journal arrives newest-first, and these re-sort defensively
// and cap it so a long journal never floods the tab. Off-runtime environments
// answer unknown commands with null, so every entry point coerces bad input.

import type { SftpHistoryRecordDto } from '#lib/bindings';

/** Most rows the history panel lists; anything beyond the cap is counted, not shown. */
export const HISTORY_LIMIT = 50;

/** The integrity verdict as the panel colors it: a green pass, a grey unknown,
 *  a red fail. Anything unrecognised degrades to `unavailable` — a verdict we
 *  cannot read is never a pass. */
export type IntegrityBadge = 'verified' | 'unavailable' | 'failed';

export function integrityBadge(integrity: string): IntegrityBadge {
  if (integrity === 'verified') return 'verified';
  if (integrity === 'failed') return 'failed';
  return 'unavailable';
}

/** Newest first, capped at `limit` rows. Malformed input coerces to an empty
 *  list so callers never iterate a missing journal. */
export function formatHistoryRows(
  rows: SftpHistoryRecordDto[] | null | undefined,
  limit: number = HISTORY_LIMIT
): SftpHistoryRecordDto[] {
  if (!Array.isArray(rows)) return [];
  const valid = rows.filter((row) => row != null && typeof row.ts_ms === 'number');
  return [...valid].sort((a, b) => b.ts_ms - a.ts_ms).slice(0, limit);
}

/** How many records the cap hides — the panel counts them in one line. */
export function historyHiddenCount(
  rows: SftpHistoryRecordDto[] | null | undefined,
  limit: number = HISTORY_LIMIT
): number {
  if (!Array.isArray(rows)) return 0;
  return Math.max(0, rows.length - limit);
}