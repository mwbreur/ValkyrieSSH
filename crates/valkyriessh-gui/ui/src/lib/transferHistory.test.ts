import { describe, expect, it } from 'vitest';

import {
  HISTORY_LIMIT,
  formatHistoryRows,
  historyHiddenCount,
  integrityBadge
} from './transferHistory';
import { checksumDigest, recheckVerdict } from './transferHistory';
import type { SftpHistoryRecordDto } from './bindings';

function record(ts: number, over: Partial<SftpHistoryRecordDto> = {}): SftpHistoryRecordDto {
  return {
    ts_ms: ts,
    session_id: 1,
    item_id: ts,
    label: `rec-${ts}`,
    direction: 'download',
    source: `/r/${ts}`,
    target: '/local',
    state: 'done',
    attempts: 1,
    last_error: null,
    integrity: 'verified',
    verified_bytes: ts,
    checksum: null,
    ...over
  };
}

describe('formatHistoryRows', () => {
  it('orders newest first even when the journal arrives shuffled', () => {
    const rows = [record(100), record(300), record(200)];
    expect(formatHistoryRows(rows).map((row) => row.ts_ms)).toEqual([300, 200, 100]);
  });

  it('caps the list at the default limit and keeps the newest', () => {
    const rows = Array.from({ length: 60 }, (_, i) => record(i));
    const shown = formatHistoryRows(rows);
    expect(shown).toHaveLength(HISTORY_LIMIT);
    expect(shown[0].ts_ms).toBe(59);
  });

  it('accepts a smaller limit when asked', () => {
    const rows = [record(1), record(2), record(3)];
    expect(formatHistoryRows(rows, 2)).toHaveLength(2);
  });

  it('coerces missing or malformed input to an empty list', () => {
    expect(formatHistoryRows(null)).toEqual([]);
    expect(formatHistoryRows(undefined)).toEqual([]);
    expect(formatHistoryRows('not a list' as never)).toEqual([]);
    // A record without a timestamp cannot be ordered; it drops out.
    expect(formatHistoryRows([record(5), { ...record(9), ts_ms: undefined as never }])).toHaveLength(1);
  });

  it('does not mutate the journal it was given', () => {
    const rows = [record(100), record(200)];
    formatHistoryRows(rows);
    expect(rows.map((row) => row.ts_ms)).toEqual([100, 200]);
  });
});

describe('historyHiddenCount', () => {
  it('counts what the cap hides, never negative', () => {
    expect(historyHiddenCount(Array.from({ length: 60 }, (_, i) => record(i)))).toBe(10);
    expect(historyHiddenCount([record(1)])).toBe(0);
    expect(historyHiddenCount(null)).toBe(0);
  });
});

describe('integrityBadge', () => {
  it('maps the three verdicts through', () => {
    expect(integrityBadge('verified')).toBe('verified');
    expect(integrityBadge('unavailable')).toBe('unavailable');
    expect(integrityBadge('failed')).toBe('failed');
  });

  it('degrades anything unrecognised to unavailable — never a pass', () => {
    expect(integrityBadge('')).toBe('unavailable');
    expect(integrityBadge('bogus')).toBe('unavailable');
  });
});

describe('recheckVerdict', () => {
  it('maps the three live verdicts through', () => {
    expect(recheckVerdict('match')).toBe('match');
    expect(recheckVerdict('mismatch')).toBe('mismatch');
    expect(recheckVerdict('absent')).toBe('absent');
  });

  it('degrades anything unrecognised to no-baseline — never a pass', () => {
    expect(recheckVerdict('')).toBe('no-baseline');
    expect(recheckVerdict('bogus')).toBe('no-baseline');
  });
});

describe('checksumDigest', () => {
  it('truncates long hex digests with an ellipsis', () => {
    expect(
      checksumDigest('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')
    ).toBe('ba7816bf8f01…');
  });

  it('keeps short digests whole, lowercases and rejects non-hex', () => {
    expect(checksumDigest('abcdef')).toBe('abcdef');
    expect(checksumDigest('  AB7816  ')).toBe('ab7816');
    expect(checksumDigest(null)).toBeNull();
    expect(checksumDigest('zzz-not-hex')).toBeNull();
  });
});