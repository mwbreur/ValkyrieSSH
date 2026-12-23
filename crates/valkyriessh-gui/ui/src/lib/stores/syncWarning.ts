// Issue #291: cloud-sync config-read degradation surfaced by the background loop.
// Holds the current warning message, or null once the config reads again (the
// backend clears it exactly once on recovery). Secret-free by construction.
import { writable } from 'svelte/store';

export const syncConfigWarning = writable<string | null>(null);