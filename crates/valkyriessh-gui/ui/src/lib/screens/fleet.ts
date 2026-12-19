// Fleet health matrix view-model (#221, F2 of #189). Pure logic only — the Svelte
// screen supplies state and renders. Mirrors the TUI semantics (ui/fleet.rs): one row
// per scanned host in request order, degraded metrics as an em-dash — never blank,
// never an error string — unreachable hosts show their error verbatim, and cancelled
// rows keep the Cancelled state so nothing is silently dropped.

import type { FleetReportDto, HostResultDto, HostStateDto } from '#lib/bindings';
import type { Status } from '#lib/theme/status';

/** Degraded metric cell (#220 acceptance rule): never blank, never an error string. */
export const DASH = '—';

/** Core state -> the StatusDot vocabulary (theme/status.ts). Unreachable reads as
 *  crit; cancelled is neutral `off` — the scan stopped before that host reported. */
export function hostStateToStatus(state: HostStateDto): Status {
  switch (state) {
    case 'healthy':
      return 'ok';
    case 'warning':
      return 'warn';
    case 'critical':
      return 'crit';
    case 'unreachable':
      return 'crit';
    case 'cancelled':
      return 'off';
  }
}

/** The word beside the dot — same vocabulary the TUI matrix prints. */
export function stateLabel(state: HostStateDto): string {
  switch (state) {
    case 'healthy':
      return 'ok';
    case 'warning':
      return 'warn';
    case 'critical':
      return 'crit';
    case 'unreachable':
      return 'down';
    case 'cancelled':
      return 'cancelled';
  }
}

/** A metric cell: rounded percentage, or the em-dash when the probe produced none. */
export function formatMetric(percent: number | null | undefined): string {
  return percent == null ? DASH : `${Math.round(percent)}%`;
}

/** One matrix row, pre-mapped for rendering. */
export interface FleetRow {
  name: string;
  state: HostStateDto;
  status: Status;
  label: string;
  cpu: string;
  mem: string;
  disk: string;
  /** Unreachable: the probe error verbatim (or 'unreachable'). Cancelled: the
   *  cancelled notice. Metric rows: null — degraded fields live in cpu/mem/disk, so
   *  a degraded row and an unreachable one can never look alike. */
  detail: string | null;
}

export function toRow(r: HostResultDto): FleetRow {
  const snap = r.snapshot;
  return {
    name: r.name,
    state: r.state,
    status: hostStateToStatus(r.state),
    label: stateLabel(r.state),
    cpu: formatMetric(snap?.cpuPercent),
    mem: formatMetric(snap?.memPercent),
    disk: formatMetric(snap?.diskPercent),
    detail:
      r.state === 'unreachable'
        ? (r.error ?? 'unreachable')
        : r.state === 'cancelled'
          ? 'scan cancelled before this host reported'
          : null,
  };
}

export function toRows(report: FleetReportDto): FleetRow[] {
  return report.results.map(toRow);
}

/** Header-line counts derived from the report — mirrors `FleetReport::count` (core). */
export interface FleetCounts {
  total: number;
  healthy: number;
  warning: number;
  critical: number;
  unreachable: number;
  cancelled: number;
}

export function fleetCounts(report: FleetReportDto): FleetCounts {
  const counts: FleetCounts = {
    total: report.results.length,
    healthy: 0,
    warning: 0,
    critical: 0,
    unreachable: 0,
    cancelled: 0,
  };
  for (const r of report.results) counts[r.state] += 1;
  return counts;
}

/** Client-side mirror of the backend scoping (`commands/fleet.rs::fleet_targets`), so
 *  the run button can state how many hosts are in scope before the click. Empty filter
 *  = every saved host; otherwise any selected tag matches — the dashboard chip rule. */
export function hostsInScope<T extends { tags: string[] }>(
  hosts: T[],
  tagFilter: string[]
): T[] {
  if (tagFilter.length === 0) return [...hosts];
  return hosts.filter((h) => tagFilter.some((tag) => h.tags.includes(tag)));
}

/** Run-button hint, TUI parity ("scan N host(s) in scope"). */
export function scopeSummary(hostCount: number): string {
  return `Scan ${hostCount} host${hostCount === 1 ? '' : 's'}`;
}