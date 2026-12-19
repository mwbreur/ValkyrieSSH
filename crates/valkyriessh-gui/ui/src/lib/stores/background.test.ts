// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

// Fake Tauri layers: plugin-store settings.json and the native window background.
// Fresh module graphs isolate each store singleton from prior tests.
const backend = { get: vi.fn(), set: vi.fn(), save: vi.fn() };
const win = { setBackgroundColor: vi.fn() };
vi.mock('@tauri-apps/plugin-store', () => ({ load: vi.fn(async () => backend) }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn(() => win) }));

async function freshStores() {
  vi.resetModules();
  return import('./background');
}

describe('background stores', () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.setAttribute('data-theme', 'dark');
    document.documentElement.style.removeProperty('--window-bg');
    backend.get.mockReset().mockResolvedValue(undefined);
    backend.set.mockReset().mockResolvedValue(undefined);
    backend.save.mockReset().mockResolvedValue(undefined);
    win.setBackgroundColor.mockReset().mockResolvedValue(undefined);
  });

  it('applies the localStorage window mirror synchronously on module load and syncs the native window', async () => {
    localStorage.setItem(
      'valkyriessh-window-bg',
      JSON.stringify({ color: '#112233', opacity: 60 })
    );
    const { windowBackground } = await freshStores();
    expect(get(windowBackground)).toEqual({ color: '#112233', opacity: 60 });
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(17, 34, 51, 0.6)'
    );
    await vi.waitFor(() => {
      expect(win.setBackgroundColor).toHaveBeenCalledWith([0, 0, 0, 0]);
    });
  });

  it('follows the active theme when color is null and re-syncs on theme change', async () => {
    localStorage.setItem(
      'valkyriessh-window-bg',
      JSON.stringify({ color: null, opacity: 50 })
    );
    const { windowBackground } = await freshStores();
    const { theme } = await import('#lib/stores/theme');
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(11, 15, 26, 0.5)'
    );

    theme.set('light');
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(234, 239, 245, 0.5)'
    );
    expect(get(windowBackground)).toEqual({ color: null, opacity: 50 });
    await vi.waitFor(() => {
      expect(win.setBackgroundColor).toHaveBeenLastCalledWith([0, 0, 0, 0]);
    });

    // Restoring full opacity makes the native layer opaque again (light theme here).
    windowBackground.setOpacity(100);
    await vi.waitFor(() => {
      expect(win.setBackgroundColor).toHaveBeenLastCalledWith([234, 239, 245, 255]);
      expect(backend.set).toHaveBeenLastCalledWith('windowBackground', {
        color: null,
        opacity: 100
      });
    });
  });

  it('updates color/opacity/reset with immediate mirror and debounced persistence', async () => {
    const { windowBackground } = await freshStores();
    windowBackground.setColor('#ABC');
    windowBackground.setOpacity(40);

    expect(get(windowBackground)).toEqual({ color: '#aabbcc', opacity: 40 });
    expect(JSON.parse(localStorage.getItem('valkyriessh-window-bg') ?? 'null')).toEqual({
      color: '#aabbcc',
      opacity: 40
    });
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(170, 187, 204, 0.4)'
    );
    expect(backend.set).not.toHaveBeenCalled();

    await vi.waitFor(
      () => {
        expect(backend.set).toHaveBeenCalledWith('windowBackground', {
          color: '#aabbcc',
          opacity: 40
        });
      },
      { timeout: 1200 }
    );
    expect(backend.set).toHaveBeenCalledTimes(1);
    expect(backend.save).toHaveBeenCalled();

    windowBackground.reset();
    expect(get(windowBackground)).toEqual({ color: null, opacity: 100 });
    expect(JSON.parse(localStorage.getItem('valkyriessh-window-bg') ?? 'null')).toEqual({
      color: null,
      opacity: 100
    });
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(11, 15, 26, 1)'
    );
    await vi.waitFor(
      () => {
        expect(backend.set).toHaveBeenLastCalledWith('windowBackground', {
          color: null,
          opacity: 100
        });
      },
      { timeout: 1200 }
    );
  });

  it('hydrates both stores from the canonical plugin-store keys and mirrors locally', async () => {
    backend.get.mockImplementation(async (key: string) => {
      if (key === 'windowBackground') return { color: '#A1B2C3', opacity: 25 };
      if (key === 'terminalBackground') return { color: '#010203', opacity: 35 };
      return undefined;
    });
    const { windowBackground, terminalBackground } = await freshStores();
    await Promise.all([windowBackground.hydrate(), terminalBackground.hydrate()]);

    expect(get(windowBackground)).toEqual({ color: '#a1b2c3', opacity: 25 });
    expect(get(terminalBackground)).toEqual({ color: '#010203', opacity: 35 });
    expect(JSON.parse(localStorage.getItem('valkyriessh-window-bg') ?? 'null')).toEqual({
      color: '#a1b2c3',
      opacity: 25
    });
    expect(JSON.parse(localStorage.getItem('valkyriessh-terminal-bg') ?? 'null')).toEqual({
      color: '#010203',
      opacity: 35
    });
    expect(document.documentElement.style.getPropertyValue('--window-bg')).toBe(
      'rgba(161, 178, 195, 0.25)'
    );
  });

  it('hydrate does not clobber a fresh user change', async () => {
    backend.get.mockResolvedValue({ color: '#111111', opacity: 90 });
    const { windowBackground } = await freshStores();
    windowBackground.setColor('#222222');
    await windowBackground.hydrate();
    expect(get(windowBackground).color).toBe('#222222');
    await vi.waitFor(
      () => {
        expect(backend.set).toHaveBeenCalledWith(
          'windowBackground',
          expect.objectContaining({ color: '#222222' })
        );
      },
      { timeout: 1200 }
    );
  });

  it('persists the global terminal background independently and mirrors its localStorage key', async () => {
    const { terminalBackground } = await freshStores();
    terminalBackground.setColor('#ABCDEF');
    terminalBackground.setOpacity(75);

    expect(get(terminalBackground)).toEqual({ color: '#abcdef', opacity: 75 });
    expect(JSON.parse(localStorage.getItem('valkyriessh-terminal-bg') ?? 'null')).toEqual({
      color: '#abcdef',
      opacity: 75
    });
    expect(localStorage.getItem('valkyriessh-window-bg')).toBeNull();

    await vi.waitFor(
      () => {
        expect(backend.set).toHaveBeenCalledWith('terminalBackground', {
          color: '#abcdef',
          opacity: 75
        });
      },
      { timeout: 1200 }
    );

    terminalBackground.reset();
    expect(get(terminalBackground)).toEqual({ color: null, opacity: 100 });
    await vi.waitFor(
      () => {
        expect(backend.set).toHaveBeenLastCalledWith('terminalBackground', {
          color: null,
          opacity: 100
        });
      },
      { timeout: 1200 }
    );
  });
});
