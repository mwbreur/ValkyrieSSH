import { get, writable } from 'svelte/store';
import { theme, type Theme } from '#lib/stores/theme';
import {
  DEFAULT_BACKGROUND,
  clampOpacity,
  hexToRgb,
  normalizeHex,
  resolveWindowBackground,
  sanitizeBackgroundSetting,
  type BackgroundSetting,
  type ResolvedBackground
} from '#lib/theme/background';

// Global window + terminal background preferences. Persisted through
// tauri-plugin-store (`settings.json`) with localStorage mirrors for the no-FOUC
// pre-paint script; the window store also keeps the CSS variable and native window
// background in sync with the active theme.

export const WINDOW_BACKGROUND_LOCAL_KEY = 'valkyriessh-window-bg';
export const TERMINAL_BACKGROUND_LOCAL_KEY = 'valkyriessh-terminal-bg';
export const BACKGROUND_PERSIST_DEBOUNCE_MS = 150;

const STORE_FILE = 'settings.json';
const WINDOW_BACKGROUND_STORE_KEY = 'windowBackground';
const TERMINAL_BACKGROUND_STORE_KEY = 'terminalBackground';

function readLocal(localKey: string): BackgroundSetting {
  try {
    const raw = localStorage.getItem(localKey);
    return sanitizeBackgroundSetting(raw ? JSON.parse(raw) : null);
  } catch {
    return { ...DEFAULT_BACKGROUND };
  }
}

function mirrorLocal(localKey: string, prefs: BackgroundSetting): void {
  try {
    localStorage.setItem(localKey, JSON.stringify(prefs));
  } catch {
    // localStorage unavailable (hardened webview): the store copy is canonical.
  }
}

async function persistStore(storeKey: string, prefs: BackgroundSetting): Promise<void> {
  try {
    const { load } = await import('@tauri-apps/plugin-store');
    const store = await load(STORE_FILE);
    await store.set(storeKey, prefs);
    await store.save();
  } catch {
    // Not under Tauri (tests, vite preview): the localStorage mirror suffices.
  }
}

function createBackgroundStore(
  localKey: string,
  storeKey: string,
  onApplied?: (prefs: BackgroundSetting) => void
) {
  const initial = readLocal(localKey);
  const store = writable<BackgroundSetting>(initial);
  let current = initial;
  let interacted = false;
  let persistTimer: ReturnType<typeof setTimeout> | undefined;

  function schedulePersist(prefs: BackgroundSetting): void {
    if (persistTimer !== undefined) clearTimeout(persistTimer);
    persistTimer = setTimeout(() => {
      persistTimer = undefined;
      void persistStore(storeKey, prefs);
    }, BACKGROUND_PERSIST_DEBOUNCE_MS);
  }

  function apply(next: BackgroundSetting, user: boolean): void {
    const clean = sanitizeBackgroundSetting(next);
    current = clean;
    store.set(clean);
    mirrorLocal(localKey, clean);
    onApplied?.(clean);
    if (user) {
      interacted = true;
      schedulePersist(clean);
    }
  }

  function update(
    change:
      | Partial<BackgroundSetting>
      | ((current: BackgroundSetting) => Partial<BackgroundSetting>)
  ): void {
    const delta = typeof change === 'function' ? change(current) : change;
    const merged: BackgroundSetting = {
      color: 'color' in delta && delta.color !== undefined ? delta.color : current.color,
      opacity: 'opacity' in delta && delta.opacity !== undefined ? delta.opacity : current.opacity
    };
    apply(merged, true);
  }

  return {
    subscribe: store.subscribe,
    /** The current value, for event handlers that should not subscribe. */
    get: (): BackgroundSetting => current,
    /** Replace the whole setting (validated/sanitized). */
    set(next: BackgroundSetting | { color?: unknown; opacity?: unknown }): void {
      apply(sanitizeBackgroundSetting(next), true);
    },
    /** Change one field at a time without dropping the other. */
    update,
    /** Set the colour; null follows the active theme default. */
    setColor(color: string | null): void {
      if (color === null) {
        apply({ ...current, color: null }, true);
        return;
      }
      const normalized = normalizeHex(color);
      if (normalized === null) return;
      apply({ ...current, color: normalized }, true);
    },
    /** Set the opacity percentage (clamped to 0..100). */
    setOpacity(opacity: number): void {
      apply({ ...current, opacity: clampOpacity(opacity) }, true);
    },
    /** Back to colour null / 100% opacity. */
    reset(): void {
      apply({ ...DEFAULT_BACKGROUND }, true);
    },
    /** Reconcile with the canonical tauri-plugin-store value once Tauri is reachable. */
    async hydrate(): Promise<void> {
      try {
        const { load } = await import('@tauri-apps/plugin-store');
        const store = await load(STORE_FILE);
        const saved = await store.get<unknown>(storeKey);
        if (!interacted && saved !== undefined && saved !== null) {
          apply(sanitizeBackgroundSetting(saved), false);
        }
      } catch {
        // Store unreachable: keep the painted/localStorage value.
      }
    }
  };
}

function applyWindowCss(prefs: BackgroundSetting, currentTheme: Theme): ResolvedBackground {
  const resolved = resolveWindowBackground(currentTheme, prefs);
  if (typeof document !== 'undefined') {
    document.documentElement.style.setProperty('--window-bg', resolved.css);
  }
  return resolved;
}

async function syncNativeWindowBackground(resolved: ResolvedBackground): Promise<void> {
  try {
    const rgb = hexToRgb(resolved.color);
    if (rgb === null) return;
    // Opaque: paint the native layer the same solid colour so a failed/slow page
    // load never shows a transparent window. Translucent: keep the native layer
    // clear and let the single rgba() document background reveal the desktop —
    // painting the same alpha natively too would composite twice and darken it.
    const color: [number, number, number, number] =
      resolved.opacity >= 100 ? [rgb.r, rgb.g, rgb.b, 255] : [0, 0, 0, 0];
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setBackgroundColor(color);
  } catch {
    // No native window (tests, vite preview): the CSS variable still paints the shell.
  }
}

function applyWindowBackground(prefs: BackgroundSetting, currentTheme: Theme = get(theme)): void {
  const resolved = applyWindowCss(prefs, currentTheme);
  void syncNativeWindowBackground(resolved);
}

function createWindowBackground() {
  const base = createBackgroundStore(
    WINDOW_BACKGROUND_LOCAL_KEY,
    WINDOW_BACKGROUND_STORE_KEY,
    (prefs) => applyWindowBackground(prefs)
  );
  // Fires synchronously on module load (no-FOUC-consistent first paint) and again
  // whenever the light/dark theme flips, so a null colour keeps following the theme.
  theme.subscribe((currentTheme) => applyWindowBackground(base.get(), currentTheme));
  return base;
}

function createTerminalBackground() {
  return createBackgroundStore(
    TERMINAL_BACKGROUND_LOCAL_KEY,
    TERMINAL_BACKGROUND_STORE_KEY
  );
}

export const windowBackground = createWindowBackground();
export const terminalBackground = createTerminalBackground();
