import { get, writable } from 'svelte/store';
import {
  clampFontSize,
  sanitizeFontFamily,
  terminalFont,
  type TerminalFontPrefs
} from './terminalFont';

// Named saved terminal appearance profiles (issue 296 slice). A profile captures
// exactly what the terminalFont store owns today — font family + size — nothing
// invented beyond those two fields. Persistence mirrors workspaceLayout/terminalFont:
// a localStorage mirror for first paint plus the canonical tauri-plugin-store
// `settings.json` entry behind it, with hydrate respecting user edits.

export interface TerminalProfile {
  name: string;
  fontFamily: string;
  fontSize: number;
}

const LOCAL_KEY = 'valkyriessh-terminal-profiles';
const STORE_FILE = 'settings.json';
const STORE_KEY = 'terminalProfiles';
const MAX_PROFILE_NAME_LEN = 40;

export function sanitizeProfileName(raw: unknown): string {
  if (typeof raw !== 'string') return '';
  return raw.replace(/[\r\n]/g, '').trim().slice(0, MAX_PROFILE_NAME_LEN);
}

function profileFrom(raw: unknown): TerminalProfile | null {
  const v = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
  const name = sanitizeProfileName(v.name);
  if (!name) return null;
  return {
    name,
    fontFamily: sanitizeFontFamily(v.fontFamily),
    fontSize: clampFontSize(v.fontSize)
  };
}

/** Migration-safe parse: garbage in → sanitized list out. Entries without a usable
 *  name are dropped; duplicate names keep the first occurrence; fields fall back to
 *  the terminalFont defaults via its own clamps. */
export function parseProfiles(raw: unknown): TerminalProfile[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: TerminalProfile[] = [];
  for (const entry of raw) {
    const p = profileFrom(entry);
    if (p !== null && !seen.has(p.name)) {
      seen.add(p.name);
      out.push(p);
    }
  }
  return out;
}

/** Upsert: a known name is replaced in place, a new name appends. Invalid names no-op. */
export function addProfile(
  list: TerminalProfile[],
  name: string,
  prefs: Pick<TerminalFontPrefs, 'fontFamily' | 'fontSize'>
): TerminalProfile[] {
  const clean = sanitizeProfileName(name);
  if (!clean) return list;
  const profile: TerminalProfile = {
    name: clean,
    fontFamily: sanitizeFontFamily(prefs.fontFamily),
    fontSize: clampFontSize(prefs.fontSize)
  };
  return list.some((p) => p.name === clean)
    ? list.map((p) => (p.name === clean ? profile : p))
    : [...list, profile];
}

/** Patch one profile's fields (sanitized through the terminalFont clamps); no-op when
 *  the name is unknown or empty. */
export function updateProfile(
  list: TerminalProfile[],
  name: string,
  patch: Partial<Pick<TerminalProfile, 'fontFamily' | 'fontSize'>>
): TerminalProfile[] {
  const clean = sanitizeProfileName(name);
  if (!clean) return list;
  return list.map((p) => {
    if (p.name !== clean) return p;
    const next: TerminalProfile = { ...p };
    if (patch.fontFamily !== undefined) next.fontFamily = sanitizeFontFamily(patch.fontFamily);
    if (patch.fontSize !== undefined) next.fontSize = clampFontSize(patch.fontSize);
    return next;
  });
}

export function removeProfile(list: TerminalProfile[], name: string): TerminalProfile[] {
  const clean = sanitizeProfileName(name);
  return list.filter((p) => p.name !== clean);
}

/** Pure lookup used by apply: the named profile, or null when absent. */
export function findProfile(list: TerminalProfile[], name: string): TerminalProfile | null {
  const clean = sanitizeProfileName(name);
  return list.find((p) => p.name === clean) ?? null;
}

function readLocal(): TerminalProfile[] {
  try {
    const raw = localStorage.getItem(LOCAL_KEY);
    return parseProfiles(raw ? JSON.parse(raw) : null);
  } catch {
    return [];
  }
}

function mirrorLocal(list: TerminalProfile[]): void {
  try {
    localStorage.setItem(LOCAL_KEY, JSON.stringify(list));
  } catch {
    // localStorage unavailable
  }
}

async function persistStore(list: TerminalProfile[]): Promise<void> {
  try {
    const { load } = await import('@tauri-apps/plugin-store');
    const store = await load(STORE_FILE);
    await store.set(STORE_KEY, list);
    await store.save();
  } catch {
    // Not under Tauri
  }
}

function createTerminalProfiles() {
  const store = writable<TerminalProfile[]>(readLocal());
  let interacted = false;

  function commit(next: TerminalProfile[], user: boolean): void {
    store.set(next);
    mirrorLocal(next);
    if (user) {
      interacted = true;
      void persistStore(next);
    }
  }

  return {
    subscribe: store.subscribe,
    get: (): TerminalProfile[] => get(store),

    /** Save the CURRENT terminalFont settings under `name` (upsert on known names). */
    save(name: string): TerminalProfile[] {
      const clean = sanitizeProfileName(name);
      if (!clean) return get(store);
      const next = addProfile(get(store), clean, get(terminalFont));
      commit(next, true);
      return next;
    },

    update(name: string, patch: Partial<Pick<TerminalProfile, 'fontFamily' | 'fontSize'>>): TerminalProfile[] {
      const next = updateProfile(get(store), name, patch);
      commit(next, true);
      return next;
    },

    remove(name: string): TerminalProfile[] {
      const next = removeProfile(get(store), name);
      commit(next, true);
     return next;
    },

    /** Apply a saved profile's font settings to the live terminalFont store. */
    apply(name: string): boolean {
      const profile = findProfile(get(store), name);
      if (profile === null) return false;
      terminalFont.setFontFamily(profile.fontFamily);
      terminalFont.setFontSize(profile.fontSize);
      return true;
    },

    async hydrate(): Promise<void> {
      try {
        const { load } = await import('@tauri-apps/plugin-store');
        const handle = await load(STORE_FILE);
        const saved = await handle.get<unknown>(STORE_KEY);
        if (!interacted && saved !== undefined && saved !== null) {
          store.set(parseProfiles(saved));
        }
      } catch {
        // Not under Tauri
      }
    }
  };
}

export const terminalProfiles = createTerminalProfiles();
