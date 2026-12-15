import { get, writable } from "svelte/store";
import type { ThresholdConfigDto } from "#lib/bindings";
import { loadThresholdConfig } from "#lib/ipc/commands";
import { applyGlobalDefaults } from "#lib/stores/metricThresholds";

// Global metric warning/critical thresholds (issue #53): the fallback for hosts
// without a per-host rule. Mirrors the confirmations store shape — one cached
// load, in-place set after a save. Both paths also retune `resolveThreshold`'s
// module-level default so metric colouring honours the shared config.
const config = writable<ThresholdConfigDto | null>(null);

let loading: Promise<ThresholdConfigDto> | null = null;

export const thresholdsStore = {
  subscribe: config.subscribe,

  get value(): ThresholdConfigDto | null {
    return get(config);
  },

  async load(): Promise<ThresholdConfigDto> {
    const current = get(config);
    if (current) return current;
    if (loading) return loading;

    loading = loadThresholdConfig();
    try {
      const next = await loading;
      config.set(next);
      applyGlobalDefaults(next.warnPercent, next.critPercent);
      return next;
    } finally {
      loading = null;
    }
  },

  set(next: ThresholdConfigDto): void {
    config.set(next);
    applyGlobalDefaults(next.warnPercent, next.critPercent);
  },
};