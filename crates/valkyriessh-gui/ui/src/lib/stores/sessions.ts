import { get, writable } from 'svelte/store';
import type { Status } from '#lib/theme';
import type { TerminalBackgroundOverride } from '#lib/theme/background';
import {
  parseSavedTabs,
  sanitizeTmuxSessionName,
  serializeSavedTabs,
  type SavedTerminalTab
} from '#lib/screens/terminalReconnect';
import { recentSessions, recordSession } from '#lib/ipc/commands';
import { generalConfigStore } from '#lib/stores/generalConfig';

const SAVED_TABS_LOCAL_KEY = 'valkyriessh-saved-tabs';
const STORE_FILE = 'settings.json';
const SAVED_TABS_STORE_KEY = 'savedTerminalTabs';

function readLocalSavedTabs(): SavedTerminalTab[] {
  try {
    const raw = localStorage.getItem(SAVED_TABS_LOCAL_KEY);
    return parseSavedTabs(raw ? JSON.parse(raw) : null);
  } catch {
    return [];
  }
}

function mirrorLocalSavedTabs(tabs: SavedTerminalTab[]): void {
  try {
    localStorage.setItem(SAVED_TABS_LOCAL_KEY, JSON.stringify(tabs));
  } catch {
    // localStorage unavailable (hardened webview): the plugin store copy is canonical.
  }
}

// Opt-in flag (#305 slice 2): read from the persisted config at boot and kept in
// step by the Settings toggle. Off -> nothing is recorded or restored; on -> the
// restore list may repopulate (tabs still stay closed until Reconnect).
let persistEnabled = false;

export function setPersistEnabled(enabled: boolean): void {
  persistEnabled = enabled;
}

async function persistSavedTabs(tabs: SavedTerminalTab[]): Promise<void> {
  try {
    const { load } = await import('@tauri-apps/plugin-store');
    const store = await load(STORE_FILE);
    await store.set(SAVED_TABS_STORE_KEY, tabs);
    await store.save();
  } catch {
    // Not under Tauri (tests, vite preview).
  }
}

// The open terminal/SFTP tabs (tech-gui.md §2, §3.5). Spawners append a row here;
// Stage 3 makes the sessions real (live PTY / SFTP). Ids come from one monotonic
// space so a closed tab's id is never reused and terminal/SFTP ids never collide in
// the frontend.
export type SessionKind = 'terminal' | 'sftp';
// 'closed': the remote side ended a terminal that showed output, or a tab was restored
// from a previous app session without auto-connecting; its tab stays readable/reconnectable.
export type SessionStatus = 'connecting' | 'connected' | 'failed' | 'closed' | 'unknown';

/** Session state on the shared server-state palette — one source for every session dot
 *  (sidebar row + command palette) so the two never drift. */
export const sessionStatusDot: Record<SessionStatus, Status> = {
  connecting: 'unknown',
  connected: 'ok',
  failed: 'crit',
  closed: 'off',
  unknown: 'unknown'
};

export interface Session {
  id: number;
  kind: SessionKind;
  hostName: string;
  status: SessionStatus;
  /** The backend public session id, set once `terminal_open` resolves (tech-gui.md
   *  §3.4). Undefined while connecting; the id crossing IPC is always this public id. */
  termId?: number;
  /** Optional remembered tmux session name for reattachment (non-secret metadata). */
  tmuxSession?: string;
  /** Ephemeral per-terminal instance background override. In-memory only: never
   *  persisted with saved tabs, cleared when the session closes. */
  background?: TerminalBackgroundOverride;
  /** True when restored on startup; stays disconnected until the user clicks Reconnect. */
  restored?: boolean;
}

/** The visible session label: just the host name. The type (terminal/SFTP) is already
 *  carried by the row's type icon, so the text stays compact and readable at any width. */
export function sessionLabel(s: Session): string {
  return s.hostName;
}

/** The accessible/tooltip label: host + type, so hover and screen readers still convey
 *  the connection type the icon shows visually. */
export function sessionTitle(s: Session): string {
  return `${s.hostName} · ${s.kind}`;
}

function createSessions() {
  const { subscribe, update } = writable<Session[]>([]);
  let nextId = 1;
  let userMutated = false;

  function saveList(list: Session[]): void {
    const saved = serializeSavedTabs(list);
    mirrorLocalSavedTabs(saved);
    void persistSavedTabs(saved);
  }

  function restoreList(tabs: SavedTerminalTab[]): void {
    if (tabs.length === 0 || userMutated) return;
    update((list) => {
      if (list.length > 0) return list;
      return tabs.map((t) => ({
        id: nextId++,
        kind: 'terminal' as const,
        hostName: t.hostName,
        status: 'closed' as const,
        tmuxSession: t.tmuxSession,
        restored: true
      }));
    });
  }

  return {
    subscribe,
    spawn(kind: SessionKind, hostName: string, tmuxSession?: string): Session {
      userMutated = true;
      const cleanTmux = tmuxSession ? sanitizeTmuxSessionName(tmuxSession) ?? undefined : undefined;
      const session: Session = {
        id: nextId++,
        kind,
        hostName,
        status: 'connecting',
        ...(cleanTmux ? { tmuxSession: cleanTmux } : {})
      };
      update((list) => {
        const next = [...list, session];
        saveList(next);
        return next;
      });
      return session;
    },
    /** Record the backend public id once `terminal_open` resolves (tech-gui.md §3.4). */
    setTermId(id: number, termId: number | undefined): void {
      update((list) => list.map((s) => (s.id === id ? { ...s, termId } : s)));
    },
    /** Update a session's connection state (drives its status dot). */
    setStatus(id: number, status: SessionStatus): void {
      update((list) => list.map((s) => (s.id === id ? { ...s, status } : s)));
    },
    /** Remember or clear a tmux session name on a terminal tab. */
    setTmuxSession(id: number, tmuxSession: string | undefined): void {
      userMutated = true;
      const clean = tmuxSession ? sanitizeTmuxSessionName(tmuxSession) ?? undefined : undefined;
      update((list) => {
        const next = list.map((s) => (s.id === id ? { ...s, tmuxSession: clean } : s));
        saveList(next);
        return next;
      });
    },
    /** Clear the restored flag once the user explicitly reconnects a restored tab. */
    clearRestored(id: number): void {
      update((list) => list.map((s) => (s.id === id ? { ...s, restored: false } : s)));
    },
    /** Set or clear a terminal instance's ephemeral background override. Deliberately
     *  does not saveList: the override lives only while this session is open. */
    setBackground(id: number, background: TerminalBackgroundOverride | undefined): void {
      update((list) =>
        list.map((s) => {
          if (s.id !== id) return s;
          const next = { ...s };
          if (background === undefined) delete next.background;
          else next.background = { ...background };
          return next;
        })
      );
    },
    close(id: number): void {
      userMutated = true;
      const closing = get(sessions).find((s) => s.id === id);
      update((list) => {
        const next = list.filter((s) => s.id !== id);
        saveList(next);
        return next;
      });
      // Opt-in bookkeeping (#305): remember which host this terminal belonged to.
      // Fire-and-forget - a recording failure must never break the close itself.
      if (persistEnabled && closing?.kind === 'terminal' && closing.hostName !== undefined) {
        void recordSession(closing.hostName).catch(() => {});
      }
    },
    /** Restore non-secret terminal tab metadata from the previous app session without auto-connecting. */
    async hydrateSavedTabs(): Promise<void> {
      // #305 slice 2: the restore list is opt-in - when persist_sessions is off,
      // do nothing at all (an unreadable config counts as off; no silent restore).
      let enabled = false;
      try {
        const config = await generalConfigStore.load();
        enabled = config.persistSessions ?? false;
        persistEnabled = enabled;
      } catch {
        return;
      }
      if (!enabled) return;
      // Explicit restore list: ask the sidecar for recorded hosts. A failure here only
      // means no suggestions - saved tabs still hydrate below.
      void recentSessions()
        .then((hosts) => recentHosts.set(hosts))
        .catch(() => {});
      const localTabs = readLocalSavedTabs();
      try {
        const { load } = await import('@tauri-apps/plugin-store');
        const store = await load(STORE_FILE);
        const stored = await store.get<unknown>(SAVED_TABS_STORE_KEY);
        const parsed = stored !== undefined && stored !== null ? parseSavedTabs(stored) : localTabs;
        restoreList(parsed);
      } catch {
        restoreList(localTabs);
      }
    }
  };
}

// Issue #305: hosts recorded through the opt-in sidecar, newest first. Populated by
// `hydrateSavedTabs` only when persist_sessions is on; the dashboard offers them as an
// explicit restore list instead of silently reattaching.
export const recentHosts = writable<string[]>([]);

export const sessions = createSessions();
