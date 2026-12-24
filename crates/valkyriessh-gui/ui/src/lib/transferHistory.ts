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

/** The re-check verdict as the panel words it (#293 checksum tier): untouched
 *  (`match`), changed since journaling (`mismatch`), gone now (`absent`) or
 *  never baselined. Anything unrecognised degrades to `no-baseline` — a
 *  verdict we cannot read is never a clean pass. */
export type RecheckVerdict = 'match' | 'mismatch' | 'absent' | 'no-baseline';

export function recheckVerdict(verdict: string): RecheckVerdict {
  if (verdict === 'match') return 'match';
  if (verdict === 'mismatch') return 'mismatch';
  if (verdict === 'absent') return 'absent';
  return 'no-baseline';
}

/** Short digest for a history row: the first `len` hex chars, ellipsised when
 *  longer. Non-hex input degrades to null — never a pretty guess. */
export function checksumDigest(
  checksum: string | null | undefined,
  len: number = 12
): string | null {
  if (typeof checksum !== 'string') return null;
  const s = checksum.trim().toLowerCase();
  if (!/^[0-9a-f]+$/.test(s)) return null;
  return s.length > len ? `${s.slice(0, len)}…` : s;
}