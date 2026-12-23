import { afterEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import { get as getStore } from 'svelte/store';
import { recentHosts, sessions, sessionLabel, sessionTitle, sessionStatusDot, setPersistEnabled } from './sessions';

afterEach(() => {
  vi.unstubAllGlobals();
});

// #305 slice 2: opt-in gating - recording and restore only when the flag is on.
const cfg = { persistSessions: false };
vi.mock('#lib/ipc/commands', () => ({
  recordSession: vi.fn(async (_hostName: string) => {}),
  recentSessions: vi.fn(async () => ['web-1', 'db-2']),
}));
vi.mock('#lib/stores/generalConfig', () => ({
  generalConfigStore: { load: vi.fn(async () => cfg) },
}));

describe('opt-in gating (#305)', () => {
  it('records the host on terminal close only while enabled', async () => {
    const { recordSession } = await import('#lib/ipc/commands');
    setPersistEnabled(true);
    const a = sessions.spawn('terminal', 'web-9');
    sessions.close(a.id);
    expect(vi.mocked(recordSession)).toHaveBeenCalledWith('web-9');
    setPersistEnabled(false);
    const b = sessions.spawn('terminal', 'web-10');
    sessions.close(b.id);
    expect(vi.mocked(recordSession)).toHaveBeenCalledTimes(1);
  });

  it('does not restore saved tabs when the flag is off', async () => {
    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => {},
      removeItem: () => {},
    });
    await sessions.hydrateSavedTabs();
    expect(get(sessions)).toHaveLength(0);
    const { recentSessions } = await import('#lib/ipc/commands');
    expect(vi.mocked(recentSessions)).not.toHaveBeenCalled();
    expect(getStore(recentHosts)).toEqual([]);
  });

  it('offers the recorded hosts as a restore list when the flag is on', async () => {
    cfg.persistSessions = true;
    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => {},
      removeItem: () => {},
    });
    await sessions.hydrateSavedTabs();
    expect(getStore(recentHosts)).toEqual(['web-1', 'db-2']);
    cfg.persistSessions = false;
  });
});

// The sessions list backs the sidebar rows and the terminal layer (tech-gui.md §2,
// §3.1). Ids are monotonic (never reused) and each session carries the backend
// `termId` once `terminal_open` resolves; status drives the row dot.
describe('sessions store', () => {
  it('spawns with connecting status and a fresh monotonic id', () => {
    const a = sessions.spawn('terminal', 'web-1');
    const b = sessions.spawn('sftp', 'db-1');
    expect(b.id).toBeGreaterThan(a.id);
    expect(a.status).toBe('connecting');
    expect(a.termId).toBeUndefined();
    sessions.close(a.id);
    sessions.close(b.id);
  });

  it('records the backend termId and updates status without touching other rows', () => {
    const a = sessions.spawn('terminal', 'web-1');
    const b = sessions.spawn('terminal', 'db-1');

    sessions.setTermId(a.id, 99);
    sessions.setStatus(a.id, 'connected');

    const list = get(sessions);
    const rowA = list.find((s) => s.id === a.id);
    const rowB = list.find((s) => s.id === b.id);
    expect(rowA).toMatchObject({ termId: 99, status: 'connected' });
    // Sibling untouched — a per-id update must not bleed across rows.
    expect(rowB?.termId).toBeUndefined();
    expect(rowB?.status).toBe('connecting');

    sessions.close(a.id);
    sessions.close(b.id);
  });

  it('closing removes only the target', () => {
    const a = sessions.spawn('terminal', 'web-1');
    const b = sessions.spawn('terminal', 'db-1');
    sessions.close(a.id);
    const ids = get(sessions).map((s) => s.id);
    expect(ids).toContain(b.id);
    expect(ids).not.toContain(a.id);
    sessions.close(b.id);
  });

  it('keeps a terminal background override in memory only, isolated per session', () => {
    const storage = { getItem: vi.fn(() => null), setItem: vi.fn(), removeItem: vi.fn() };
    vi.stubGlobal('localStorage', storage);

    const a = sessions.spawn('terminal', 'web-1');
    const b = sessions.spawn('terminal', 'db-1');
    storage.setItem.mockClear();

    sessions.setBackground(a.id, { color: '#112233', opacity: 40 });
    // Ephemeral: changing it never writes the saved-tabs list.
    expect(storage.setItem).not.toHaveBeenCalled();

    let list = get(sessions);
    expect(list.find((s) => s.id === a.id)?.background).toEqual({ color: '#112233', opacity: 40 });
    expect(list.find((s) => s.id === b.id)?.background).toBeUndefined();

    // Unrelated updates (exactly what reconnecting does) keep the override.
    sessions.setStatus(a.id, 'connected');
    sessions.setTermId(a.id, 7);
    expect(get(sessions).find((s) => s.id === a.id)?.background).toEqual({
      color: '#112233',
      opacity: 40
    });

    // Normal saved-tab persistence still omits the override entirely.
    sessions.setTmuxSession(a.id, 'main');
    expect(storage.setItem).toHaveBeenCalledTimes(1);
    const saved = JSON.parse(storage.setItem.mock.calls[0][1] as string);
    expect(saved).toEqual([{ hostName: 'web-1', tmuxSession: 'main' }, { hostName: 'db-1' }]);
    expect(saved[0]).not.toHaveProperty('background');

    // Clearing with undefined returns the session to the inherited default.
    storage.setItem.mockClear();
    sessions.setBackground(a.id, undefined);
    expect(get(sessions).find((s) => s.id === a.id)?.background).toBeUndefined();
    expect(storage.setItem).not.toHaveBeenCalled();

    // Closing the session removes its ephemeral override with the row.
    sessions.setBackground(a.id, { color: '#445566', opacity: 70 });
    sessions.close(a.id);
    list = get(sessions);
    expect(list.find((s) => s.id === a.id)).toBeUndefined();
    expect(list.find((s) => s.id === b.id)?.background).toBeUndefined();
    sessions.close(b.id);
  });

  it('shows the host name alone but keeps the type in the accessible title', () => {
    const s = sessions.spawn('terminal', 'web-1');
    // Visible label drops the type (the row icon carries it); the title retains it.
    expect(sessionLabel(s)).toBe('web-1');
    expect(sessionTitle(s)).toBe('web-1 · terminal');
    expect(sessionStatusDot.connected).toBe('ok');
    expect(sessionStatusDot.failed).toBe('crit');
    expect(sessionStatusDot.connecting).toBe('unknown');
    // An ended session reads like an offline host, not like a failure.
    expect(sessionStatusDot.closed).toBe('off');
    sessions.close(s.id);
  });
});
