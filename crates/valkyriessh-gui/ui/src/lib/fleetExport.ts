// Exportable fleet status (issue #296): one row per host from the live stores,
// serialised to CSV or JSON. Pure functions only — the component owns the
// download trigger, and every rule here is unit-testable without a browser.
import type { ConnectionStatusDto, HostDto, MetricsDto } from '#lib/bindings';
import { classifyHost, type HostState } from '#lib/stores/hostSummary';
import type { MetricThresholdsMap } from '#lib/stores/metricThresholds';

export type FleetRow = {
  name: string;
  hostname: string;
  user: string;
  port: number;
  group: string;
  tags: string;
  favourite: boolean;
  state: HostState;
  cpu: number | null;
  ram: number | null;
  disk: number | null;
  gpu: number | null;
  vram: number | null;
  uptime: string;
  ageSeconds: number | null;
};

const CSV_COLUMNS = [
  'name', 'hostname', 'user', 'port', 'group', 'tags', 'favourite',
  'state', 'cpu', 'ram', 'disk', 'gpu', 'vram', 'uptime', 'ageSeconds'
] as const;

/** Rows in store order; state comes from the same classifier the summary bar uses. */
export function buildFleetRows(
  hostList: HostDto[],
  statusMap: Map<string, ConnectionStatusDto>,
  metricMap: Map<string, MetricsDto>,
  thresholdsMap?: MetricThresholdsMap
): FleetRow[] {
  return hostList.map((host) => {
    const state = classifyHost(host, statusMap, metricMap, thresholdsMap);
    // Same rule as the summary: a reachability host never carries metrics.
    const sample = host.monitoring === 'ssh' ? metricMap.get(host.name) : undefined;
    return {
      name: host.name,
      hostname: host.hostname,
      user: host.user,
      port: host.port,
      group: host.group ?? '',
      tags: host.tags.join('|'),
      favourite: host.favourite === true,
      state,
      cpu: sample?.cpuPercent ?? null,
      ram: sample?.ramPercent ?? null,
      disk: sample?.diskPercent ?? null,
      gpu: sample?.gpuPercent ?? null,
      vram: sample?.vramPercent ?? null,
      uptime: sample?.uptime ?? '',
      ageSeconds: sample?.ageSeconds ?? null
    };
  });
}

/** RFC-style quoting: any field containing a comma, quote or newline is wrapped. */
function csvField(value: string | number | boolean | null): string {
  if (value === null) return '';
  const text = String(value);
  return /[",\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export function fleetToCsv(rows: FleetRow[]): string {
  const lines = [CSV_COLUMNS.join(',')];
  for (const row of rows) {
    lines.push(CSV_COLUMNS.map((key) => csvField(row[key])).join(','));
  }
  return lines.join('\n') + '\n';
}

export function fleetToJson(rows: FleetRow[]): string {
  return JSON.stringify(rows, null, 2);
}
