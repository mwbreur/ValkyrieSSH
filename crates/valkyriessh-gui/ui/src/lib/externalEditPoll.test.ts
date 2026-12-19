import { describe, expect, it } from 'vitest';
import {
  decidePoll,
  POLL_INTERVAL_MS,
  UNOBSERVED_GRACE_MS,
  type EditorTempStat
} from './externalEditPoll';

// #250: a detached terminal editor's launcher exit is not edit completion; the
// temp file's disappearance is. These tests pin the decision the SftpView poll
// loop acts on — it must never declare an edit finished while the editor may
// still be writing.
const present = (sizeBytes = 12): EditorTempStat => ({
  exists: true,
  sizeBytes,
  modifiedMs: 1_700_000_000_000
});
const absent = (): EditorTempStat => ({ exists: false, sizeBytes: 0, modifiedMs: 0 });

describe('decidePoll', () => {
  it('keeps polling while the temp file exists, whatever its size or age', () => {
    expect(decidePoll(present(), true, 0)).toBe('keep-polling');
    // An editor that saved nothing still leaves the prepared temp behind.
    expect(decidePoll(present(0), false, 60_000)).toBe('keep-polling');
  });

  it('treats a transient stat failure as keep-polling, never closed', () => {
    // A missed IPC sample must not raise the completion dialog over a live editor.
    expect(decidePoll(null, true, 30_000)).toBe('keep-polling');
    expect(decidePoll(null, false, UNOBSERVED_GRACE_MS * 2)).toBe('keep-polling');
  });

  it('reports editor-closed once an observed file disappears', () => {
    expect(decidePoll(absent(), true, 4_000)).toBe('editor-closed');
    // Even immediately after observation — disappearance after sighting is final.
    expect(decidePoll(absent(), true, 0)).toBe('editor-closed');
  });

  it('waits out the grace window before trusting an unobserved disappearance', () => {
    // Delete-then-recreate editors blink the path mid-write; before first sighting
    // that blink is not completion.
    expect(decidePoll(absent(), false, UNOBSERVED_GRACE_MS - 1)).toBe('keep-polling');
    expect(decidePoll(absent(), false, UNOBSERVED_GRACE_MS)).toBe('editor-closed');
  });

  it('polls on a fixed cadence that outlives any single write', () => {
    expect(POLL_INTERVAL_MS).toBeGreaterThan(0);
    expect(POLL_INTERVAL_MS).toBeLessThan(UNOBSERVED_GRACE_MS);
  });
});
