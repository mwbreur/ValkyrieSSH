import { writable } from 'svelte/store';

/** Default auto-dismiss timeout for surfaced notifications (ms). */
export const ERROR_TTL_MS = 8000;

/** Configurable notification auto-dismiss options (ms; 0 = manual dismiss only). */
export const NOTIFICATION_TIMEOUT_OPTIONS = [4000, 8000, 15000, 0] as const;
export type NotificationTimeoutMs = (typeof NOTIFICATION_TIMEOUT_OPTIONS)[number];

const LOCAL_KEY = 'valkyriessh-notification-timeout';
const STORE_FILE = 'settings.json';
const STORE_KEY = 'notificationTimeoutMs';

function parseTimeout(raw: unknown): NotificationTimeoutMs {
  return NOTIFICATION_TIMEOUT_OPTIONS.find((v) => v === raw) ?? ERROR_TTL_MS;
}

function mirroredTimeout(): NotificationTimeoutMs {
  try {
    const raw = localStorage.getItem(LOCAL_KEY);
    return raw != null ? parseTimeout(Number(raw)) : ERROR_TTL_MS;
  } catch {
    return ERROR_TTL_MS;
  }
}

function createNotificationTimeout() {
  let current: NotificationTimeoutMs = mirroredTimeout();
  const { subscribe, set: setStore } = writable<NotificationTimeoutMs>(current);
  let interacted = false;

  function apply(ms: NotificationTimeoutMs, user: boolean): void {
    current = ms;
    setStore(ms);
    try {
      localStorage.setItem(LOCAL_KEY, String(ms));
    } catch {
      // ignore
    }
    if (user) {
      interacted = true;
      void (async () => {
        try {
          const { load } = await import('@tauri-apps/plugin-store');
          const store = await load(STORE_FILE);
          await store.set(STORE_KEY, ms);
          await store.save();
        } catch {
          // Not under Tauri
        }
      })();
    }
  }

  return {
    subscribe,
    get: (): NotificationTimeoutMs => current,
    set: (ms: NotificationTimeoutMs): void => apply(parseTimeout(ms), true),
    async hydrate(): Promise<void> {
      try {
        const { load } = await import('@tauri-apps/plugin-store');
        const store = await load(STORE_FILE);
        const saved = await store.get<unknown>(STORE_KEY);
        if (!interacted && saved !== undefined && saved !== null) {
          apply(parseTimeout(saved), false);
        }
      } catch {
        // Not under Tauri
      }
    }
  };
}

export const notificationTimeout = createNotificationTimeout();

/** Last error surfaced to the status bar (tech-gui.md §3.5, §4.2). Auto-clears after
 *  `notificationTimeout` (default 8s) unless set to 0 (manual dismiss only). */
function createLastError() {
  const { subscribe, set } = writable<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  return {
    subscribe,
    set(message: string | null): void {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
      set(message);
      const ttl = notificationTimeout.get();
      if (message && ttl > 0) {
        timer = setTimeout(() => {
          timer = undefined;
          set(null);
        }, ttl);
        // Node's timers keep the test event loop alive; don't hold it open (no-op in the
        // webview, whose timers have no `unref`).
        (timer as { unref?: () => void }).unref?.();
      }
    }
  };
}

export const lastError = createLastError();
