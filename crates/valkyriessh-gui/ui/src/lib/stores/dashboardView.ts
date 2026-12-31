import { writable } from 'svelte/store';

// Dashboard organisation prefs: grouping, the tag filter chips, folded sections, sort and
// the order cards were dragged into. Like the sidebar collapse (./ui.ts) they survive
// restarts: persisted
// canonically via tauri-plugin-store, mirrored to localStorage for first paint and for a
// plain browser (Playwright, vite preview).
const LOCAL_KEY = 'omnyssh-dashboard-view';
const STORE_FILE = 'settings.json';
const STORE_KEY = 'dashboardView';

/** How the dashboard orders cards: the user's own order, by name, or by status. */
export type CardSort = 'custom' | 'name' | 'status';

/** A user-saved combination of dashboard host filters (#370). */
export interface SavedHostFilter {
  id: string;
  name: string;
  tagFilter: string[];
  onlineOnly: boolean;
  favouritesOnly: boolean;
  maintenanceOnly: boolean;
}

const MAX_SAVED_FILTERS = 20;

interface DashboardView {
  /** Split the grid into one section per first tag. */
  groupByTag: boolean;
  /** Selected tag chips (issue #61); a card shows when it carries any of them. Empty = no filter. */
  tagFilter: string[];
  /** Folded sections by tag; '' is "Untagged", which no trimmed tag can be. */
  collapsed: string[];
  sort: CardSort;
  /** Hosts in the custom order, as `orderKeys` names them. */
  order: string[];
  /** Show only currently online (connected) hosts (upstream issue 147). */
  onlineOnly: boolean;
  /** Show only favourited hosts (issue #307). */
  favouritesOnly: boolean;
  /** Split the grid into one section per host group label (#307); exclusive with groupByTag. */
  groupByGroup: boolean;
  /** Keep pinned favourites at the top of the grid regardless of sort (#307). */
  pinFavourites: boolean;
  /** Show only hosts under maintenance (issue #304); mirrors the online-only chip. */
  maintenanceOnly: boolean;
  /** Individual host names hidden from the dashboard grid (upstream issue 147). */
  hiddenHosts: string[];
  /** Named host-filter presets persisted across restarts (#370). */
  savedFilters: SavedHostFilter[];
}

const SORTS: readonly CardSort[] = ['custom', 'name', 'status'];

const strings = (v: unknown): string[] =>
  Array.isArray(v) ? [...new Set(v.filter((s): s is string => typeof s === 'string'))] : [];

function parseSavedFilters(raw: unknown): SavedHostFilter[] {
  if (!Array.isArray(raw)) return [];
  const out: SavedHostFilter[] = [];
  const seenIds = new Set<string>();
  for (const item of raw) {
    if (out.length >= MAX_SAVED_FILTERS) break;
    if (typeof item !== 'object' || item === null) continue;
    const r = item as Record<string, unknown>;
    const id = typeof r.id === 'string' ? r.id.trim() : '';
    const name = typeof r.name === 'string' ? r.name.trim() : '';
    if (!id || !name || seenIds.has(id)) continue;
    seenIds.add(id);
    out.push({
      id,
      name,
      tagFilter: strings(r.tagFilter),
      onlineOnly: typeof r.onlineOnly === 'boolean' ? r.onlineOnly : false,
      favouritesOnly: typeof r.favouritesOnly === 'boolean' ? r.favouritesOnly : false,
      maintenanceOnly: typeof r.maintenanceOnly === 'boolean' ? r.maintenanceOnly : false
    });
  }
  return out;
}

/** Coerce an untrusted persisted value into a valid view, falling back per field. */
function parseView(raw: unknown): DashboardView {
  const v = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<string, unknown>;
  return {
    groupByTag: typeof v.groupByTag === 'boolean' ? v.groupByTag : false,
    tagFilter: strings(v.tagFilter),
    collapsed: strings(v.collapsed),
    sort: SORTS.find((s) => s === v.sort) ?? 'custom',
    order: strings(v.order),
    onlineOnly: typeof v.onlineOnly === 'boolean' ? v.onlineOnly : false,
    favouritesOnly: typeof v.favouritesOnly === 'boolean' ? v.favouritesOnly : false,
    groupByGroup: typeof v.groupByGroup === 'boolean' ? v.groupByGroup : false,
    pinFavourites: typeof v.pinFavourites === 'boolean' ? v.pinFavourites : false,
    maintenanceOnly: typeof v.maintenanceOnly === 'boolean' ? v.maintenanceOnly : false,
    hiddenHosts: strings(v.hiddenHosts),
    savedFilters: parseSavedFilters(v.savedFilters)
  };
}

function mirroredView(): DashboardView {
  try {
    const raw = localStorage.getItem(LOCAL_KEY);
    return parseView(raw ? JSON.parse(raw) : null);
  } catch {
    return parseView(null); // localStorage unavailable or corrupt: defaults.
  }
}

function mirrorLocal(view: DashboardView): void {
  try {
    localStorage.setItem(LOCAL_KEY, JSON.stringify(view));
  } catch {
    // localStorage unavailable (hardened webview): the store copy is canonical.
  }
}

async function persistStore(view: DashboardView): Promise<void> {
  try {
    const { load } = await import('@tauri-apps/plugin-store');
    const store = await load(STORE_FILE);
    await store.set(STORE_KEY, view);
    await store.save();
  } catch {
    // Not under Tauri (tests, vite preview): the localStorage mirror suffices.
  }
}

function createDashboardView() {
  const initial = mirroredView();
  const { subscribe, set: setStore } = writable<DashboardView>(initial);
  let current = initial;
  let interacted = false;

  // `user` marks a deliberate change: it writes the canonical store and blocks a late
  // hydrate from reverting it.
  function apply(view: DashboardView, user: boolean): void {
    current = view;
    setStore(view);
    mirrorLocal(view);
    if (user) {
      interacted = true;
      void persistStore(view);
    }
  }

  return {
    subscribe,
    // The two grouping modes are exclusive: turning one on turns the other off.
    toggleGroupByTag: () =>
      apply({ ...current, groupByTag: !current.groupByTag, groupByGroup: false }, true),
    /** Toggle splitting the grid by host group label (#307). */
    toggleGroupByGroup: () =>
      apply({ ...current, groupByGroup: !current.groupByGroup, groupByTag: false }, true),
    /** Toggle keeping pinned favourites at the top (#307). */
    togglePinFavourites: () => apply({ ...current, pinFavourites: !current.pinFavourites }, true),
    /** Add the tag to the filter, or remove it when already selected. */
    toggleTag: (tag: string) =>
      apply(
        {
          ...current,
          tagFilter: current.tagFilter.includes(tag)
            ? current.tagFilter.filter((t) => t !== tag)
            : [...current.tagFilter, tag]
        },
        true
      ),
    /** Drop every selected tag chip. */
    clearTags: () => apply({ ...current, tagFilter: [] }, true),
    /** Fold or unfold a section. */
    toggleCollapsed: (key: string) =>
      apply(
        {
          ...current,
          collapsed: current.collapsed.includes(key)
            ? current.collapsed.filter((k) => k !== key)
            : [...current.collapsed, key]
        },
        true
      ),
    setSort: (sort: CardSort) => apply({ ...current, sort }, true),
    /** Store a custom order, which is then what the dashboard shows. */
    setOrder: (order: string[]) => apply({ ...current, sort: 'custom', order }, true),
    /** Toggle filtering the dashboard to only online (connected) hosts. */
    toggleOnlineOnly: () => apply({ ...current, onlineOnly: !current.onlineOnly }, true),
    /** Toggle filtering the dashboard to only favourited hosts. */
    toggleFavouritesOnly: () => apply({ ...current, favouritesOnly: !current.favouritesOnly }, true),
    /** Toggle filtering the dashboard to only hosts under maintenance (issue #304). */
    toggleMaintenanceOnly: () => apply({ ...current, maintenanceOnly: !current.maintenanceOnly }, true),
    /** Hide or unhide an individual host on the dashboard. */
    toggleHiddenHost: (hostName: string) =>
      apply(
        {
          ...current,
          hiddenHosts: current.hiddenHosts.includes(hostName)
            ? current.hiddenHosts.filter((h) => h !== hostName)
            : [...current.hiddenHosts, hostName]
        },
        true
      ),
    /** Restore all hidden hosts to the dashboard grid. */
    unhideAllHosts: () => apply({ ...current, hiddenHosts: [] }, true),
    /** Save the active host filter combination under a user-chosen preset name (#370). */
    saveFilter: (rawName: string): SavedHostFilter | null => {
      const name = rawName.trim();
      if (!name) return null;
      const existing = current.savedFilters.find(
        (f) => f.name.toLowerCase() === name.toLowerCase()
      );
      const entry: SavedHostFilter = {
        id: existing?.id ?? `flt-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
        name,
        tagFilter: [...current.tagFilter],
        onlineOnly: current.onlineOnly,
        favouritesOnly: current.favouritesOnly,
        maintenanceOnly: current.maintenanceOnly
      };
      const next = existing
        ? current.savedFilters.map((f) => (f.id === existing.id ? entry : f))
        : [...current.savedFilters, entry].slice(-MAX_SAVED_FILTERS);
      apply({ ...current, savedFilters: next }, true);
      return entry;
    },
    /** Apply a previously saved host filter preset (#370). */
    applyFilter: (id: string) => {
      const preset = current.savedFilters.find((f) => f.id === id);
      if (!preset) return;
      apply(
        {
          ...current,
          tagFilter: [...preset.tagFilter],
          onlineOnly: preset.onlineOnly,
          favouritesOnly: preset.favouritesOnly,
          maintenanceOnly: preset.maintenanceOnly
        },
        true
      );
    },
    /** Delete a saved host filter preset by id (#370). */
    deleteFilter: (id: string) =>
      apply(
        {
          ...current,
          savedFilters: current.savedFilters.filter((f) => f.id !== id)
        },
        true
      ),
    /** Clear all active host filters (tags, online-only, favourites-only, maintenance-only). */
    resetFilters: () =>
      apply(
        {
          ...current,
          tagFilter: [],
          onlineOnly: false,
          favouritesOnly: false,
          maintenanceOnly: false
        },
        true
      ),
    /** Reconcile with the canonical tauri-plugin-store value (called from the layout's onMount). */
    async hydrate(): Promise<void> {
      try {
        const { load } = await import('@tauri-apps/plugin-store');
        const store = await load(STORE_FILE);
        const saved = await store.get<unknown>(STORE_KEY);
        if (!interacted && saved !== undefined) apply(parseView(saved), false);
      } catch {
        // Store unreachable: keep the mirrored value.
      }
    }
  };
}

export const dashboardView = createDashboardView();
