// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';

// Same persistence shape as theme.persistence.test.ts: a fake Tauri store and a fresh
// module per test, which isolates the prefs singleton (its `interacted` latch and the
// localStorage read that runs at module init). Issue #251: persistence failures must be
// visible diagnostics, never silent.
const backend = { get: vi.fn(), set: vi.fn(), save: vi.fn() };
vi.mock('@tauri-apps/plugin-store', () => ({ load: vi.fn(async () => backend) }));

const PREFS_KEY = 'valkyriessh-alert-prefs';
const DEFAULTS = { enabled: true, cooldownSeconds: 300, notifyRecovery: true, mutedHosts: [] };

const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

async function freshPrefs() {
  vi.resetModules();
  return (await import('./metricAlerts')).alertPrefs;
}

describe('metricAlerts prefs persistence diagnostics', () => {
  beforeEach(() => {
    localStorage.clear();
    warn.mockClear();
    backend.get.mockReset();
    backend.set.mockReset().mockResolvedValue(undefined);
    backend.save.mockReset().mockResolvedValue(undefined);
  });

  it('an unparseable mirror logs a diagnostic and falls back to defaults', async () => {
    localStorage.setItem(PREFS_KEY, '{not json');
    const prefs = await freshPrefs();
    expect(prefs.get()).toEqual(DEFAULTS);
    expect(warn).toHaveBeenCalledWith(
      'metricAlerts: stored alert preferences are unreadable; using defaults',
      expect.any(Error)
    );
  });

  it('a valid mirror still seeds the prefs without diagnostics', async () => {
    localStorage.setItem(PREFS_KEY, JSON.stringify({ enabled: false, cooldownSeconds: 60 }));
    const prefs = await freshPrefs();
    expect(prefs.get()).toEqual({ ...DEFAULTS, enabled: false, cooldownSeconds: 60 });
    expect(warn).not.toHaveBeenCalled();
  });

  it('a store that rejects the save logs a diagnostic and stays crash-free', async () => {
    backend.set.mockRejectedValue(new Error('disk gone'));
    const prefs = await freshPrefs();
    prefs.setEnabled(false); // fire-and-forget persistPrefs
    // In-memory state updates regardless of the persistence failure.
    expect(prefs.get().enabled).toBe(false);
    await vi.waitFor(() => {
      expect(warn).toHaveBeenCalledWith(
        'metricAlerts: alert preferences could not be saved',
        expect.any(Error)
      );
    });
  });

  it('a store that rejects hydrate logs a diagnostic without clobbering prefs', async () => {
    backend.get.mockRejectedValue(new Error('store closed'));
    const prefs = await freshPrefs();
    await expect(prefs.hydrate()).resolves.toBeUndefined();
    expect(prefs.get()).toEqual(DEFAULTS);
    expect(warn).toHaveBeenCalledWith(
      'metricAlerts: alert preferences could not be loaded from the store',
      expect.any(Error)
    );
  });

  it('hydrate applies valid stored prefs without diagnostics', async () => {
    backend.get.mockResolvedValue({
      enabled: false,
      cooldownSeconds: 120,
      notifyRecovery: true,
      mutedHosts: ['db']
    });
    const prefs = await freshPrefs();
    await prefs.hydrate();
    expect(prefs.get()).toEqual({
      enabled: false,
      cooldownSeconds: 120,
      notifyRecovery: true,
      mutedHosts: ['db']
    });
    expect(warn).not.toHaveBeenCalled();
  });
});