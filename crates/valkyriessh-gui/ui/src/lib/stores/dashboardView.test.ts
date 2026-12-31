// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

// Same persistence shape as the sidebar collapse (./ui.test.ts): a fake Tauri store
// and a fresh module per test to reset the singleton.
const backend = { get: vi.fn(), set: vi.fn(), save: vi.fn() };
vi.mock('@tauri-apps/plugin-store', () => ({ load: vi.fn(async () => backend) }));

const LOCAL_KEY = 'omnyssh-dashboard-view';

async function fresh() {
  vi.resetModules();
  return (await import('./dashboardView')).dashboardView;
}

const DEFAULTS = {
  groupByTag: false,
  tagFilter: [],
  collapsed: [],
  sort: 'custom',
  order: [],
  onlineOnly: false,
  favouritesOnly: false,
  groupByGroup: false,
  pinFavourites: false,
  maintenanceOnly: false,
  hiddenHosts: [],
  savedFilters: []
};

describe('dashboard view prefs', () => {
  beforeEach(() => {
    localStorage.clear();
    backend.get.mockReset();
    backend.set.mockReset().mockResolvedValue(undefined);
    backend.save.mockReset().mockResolvedValue(undefined);
  });

  it('starts ungrouped, unfolded, in the custom order', async () => {
    const view = await fresh();
    expect(get(view)).toEqual(DEFAULTS);
  });

  it('toggles favourites-only on and off (issue #307)', async () => {
    const view = await fresh();
    view.toggleFavouritesOnly();
    expect(get(view).favouritesOnly).toBe(true);
    view.toggleFavouritesOnly();
    expect(get(view).favouritesOnly).toBe(false);
  });

  it('the two grouping modes are mutually exclusive (#307)', async () => {
    const view = await fresh();
    view.toggleGroupByTag();
    expect(get(view).groupByTag).toBe(true);
    view.toggleGroupByGroup();
    expect(get(view).groupByGroup).toBe(true);
    expect(get(view).groupByTag).toBe(false);
    view.toggleGroupByTag();
    expect(get(view).groupByTag).toBe(true);
    expect(get(view).groupByGroup).toBe(false);
  });

  it('pin favourites toggles independently (#307)', async () => {
    const view = await fresh();
    view.togglePinFavourites();
    expect(get(view).pinFavourites).toBe(true);
    view.togglePinFavourites();
    expect(get(view).pinFavourites).toBe(false);
  });

  it('a stored view without the #307 fields falls back to off (migration-safe)', async () => {
    localStorage.setItem(LOCAL_KEY, JSON.stringify({ groupByTag: true }));
    const view = await fresh();
    expect(get(view).favouritesOnly).toBe(false);
    expect(get(view).groupByTag).toBe(true);
  });

  it('toggles tag chips on and off, and clears them all', async () => {
    const view = await fresh();
    view.toggleTag('prod');
    view.toggleTag('api');
    expect(get(view).tagFilter).toEqual(['prod', 'api']);
    view.toggleTag('prod'); // already selected: removes it
    expect(get(view).tagFilter).toEqual(['api']);
    view.clearTags();
    expect(get(view).tagFilter).toEqual([]);
  });

  it('folds and unfolds sections', async () => {
    const view = await fresh();
    view.toggleCollapsed('prod');
    view.toggleCollapsed('');
    expect(get(view).collapsed).toEqual(['prod', '']);
    view.toggleCollapsed('prod');
    expect(get(view).collapsed).toEqual(['']);
  });

  it('toggles the maintenance-only filter (issue #304)', async () => {
    const view = await fresh();
    view.toggleMaintenanceOnly();
    expect(get(view).maintenanceOnly).toBe(true);
    view.toggleMaintenanceOnly();
    expect(get(view).maintenanceOnly).toBe(false);
  });

  it('a stored order switches the sort to custom', async () => {
    const view = await fresh();
    view.setSort('name');
    expect(get(view).sort).toBe('name');
    view.setOrder(['db', 'web']);
    expect(get(view)).toMatchObject({ sort: 'custom', order: ['db', 'web'] });
  });

  it('mirrors changes to localStorage and initialises from it', async () => {
    const view = await fresh();
    view.toggleGroupByTag();
    view.toggleCollapsed('db');
    view.setOrder(['web', 'db']);
    view.setSort('status');
    view.toggleTag('prod');
    const saved = {
      groupByTag: true,
      tagFilter: ['prod'],
      collapsed: ['db'],
      sort: 'status',
      order: ['web', 'db'],
      onlineOnly: false,
      favouritesOnly: false,
      groupByGroup: false,
      pinFavourites: false,
      maintenanceOnly: false,
      hiddenHosts: [],
      savedFilters: []
    };
    expect(JSON.parse(localStorage.getItem(LOCAL_KEY) ?? '{}')).toEqual(saved);
    const reloaded = await fresh();
    expect(get(reloaded)).toEqual(saved);
  });

  it('survives a corrupt mirror', async () => {
    localStorage.setItem(LOCAL_KEY, '{not json');
    const view = await fresh();
    expect(get(view)).toEqual(DEFAULTS);
  });

  it('writes the canonical tauri-plugin-store on a user change', async () => {
    const view = await fresh();
    view.toggleGroupByTag();
    await vi.waitFor(() => {
      expect(backend.set).toHaveBeenCalledWith('dashboardView', { ...DEFAULTS, groupByTag: true });
      expect(backend.save).toHaveBeenCalled();
    });
  });

  it('hydrate applies the stored value and refreshes the mirror', async () => {
    const saved = {
      groupByTag: true,
      tagFilter: ['api'],
      collapsed: ['web'],
      sort: 'name',
      order: ['b', 'a'],
      onlineOnly: false,
      favouritesOnly: false,
      groupByGroup: false,
      pinFavourites: false,
      maintenanceOnly: false,
      hiddenHosts: [],
      savedFilters: []
    };
    backend.get.mockResolvedValue(saved);
    const view = await fresh();
    await view.hydrate();
    expect(get(view)).toEqual(saved);
    expect(JSON.parse(localStorage.getItem(LOCAL_KEY) ?? '{}')).toEqual(saved);
  });

  it('hydrate does not clobber a fresh user change', async () => {
    backend.get.mockResolvedValue({ groupByTag: false, collapsed: ['web'], sort: 'name' });
    const view = await fresh();
    view.toggleGroupByTag(); // user acts before hydrate resolves
    await view.hydrate();
    expect(get(view)).toEqual({ ...DEFAULTS, groupByTag: true });
  });

  it('hydrate falls back per field for invalid values', async () => {
    backend.get.mockResolvedValue({
      groupByTag: 'yes',
      collapsed: ['db', 1, 'db', null],
      sort: 'cpu',
      order: 'web',
      tagFilter: ['db', 2, 'db', null]
    });
    const view = await fresh();
    await view.hydrate();
    expect(get(view)).toEqual({ ...DEFAULTS, collapsed: ['db'], tagFilter: ['db'] });
  });

  it('saves, applies, updates, deletes, and resets saved host filter presets (#370)', async () => {
    const view = await fresh();
    view.toggleTag('prod');
    view.toggleOnlineOnly();
    const created = view.saveFilter('  Prod Online  ');
    expect(created).not.toBeNull();
    expect(created?.name).toBe('Prod Online');
    expect(get(view).savedFilters).toHaveLength(1);

    // Blank names are ignored.
    expect(view.saveFilter('   ')).toBeNull();

    // Reset clears active filters without deleting saved presets.
    view.resetFilters();
    expect(get(view).tagFilter).toEqual([]);
    expect(get(view).onlineOnly).toBe(false);
    expect(get(view).savedFilters).toHaveLength(1);

    // Applying the saved preset restores its exact filter flags.
    view.applyFilter(created!.id);
    expect(get(view).tagFilter).toEqual(['prod']);
    expect(get(view).onlineOnly).toBe(true);

    // Saving under the same name (case-insensitively) updates in place.
    view.toggleFavouritesOnly();
    const updated = view.saveFilter('prod online');
    expect(updated?.id).toBe(created?.id);
    expect(get(view).savedFilters).toHaveLength(1);
    expect(get(view).savedFilters[0].favouritesOnly).toBe(true);

    // Deleting removes the preset.
    view.deleteFilter(created!.id);
    expect(get(view).savedFilters).toEqual([]);
  });

  it('drops malformed savedFilters entries during hydrate (#370)', async () => {
    backend.get.mockResolvedValue({
      savedFilters: [
        { id: 'ok', name: 'Valid', tagFilter: ['web', 42], onlineOnly: true },
        { id: '', name: 'NoId' },
        { id: 'ok', name: 'DuplicateId' },
        'not-an-object'
      ]
    });
    const view = await fresh();
    await view.hydrate();
    expect(get(view).savedFilters).toEqual([
      {
        id: 'ok',
        name: 'Valid',
        tagFilter: ['web'],
        onlineOnly: true,
        favouritesOnly: false,
        maintenanceOnly: false
      }
    ]);
  });
});
