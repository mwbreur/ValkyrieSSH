import { describe, expect, it } from 'vitest';
import { get } from 'svelte/store';
import { syncConfigWarning } from './syncWarning';

describe('syncConfigWarning (#291)', () => {
  it('starts null and tracks set/clear', () => {
    expect(get(syncConfigWarning)).toBeNull();
    syncConfigWarning.set('config unreadable');
    expect(get(syncConfigWarning)).toBe('config unreadable');
    syncConfigWarning.set(null); // recovery clear from the backend
    expect(get(syncConfigWarning)).toBeNull();
  });
});