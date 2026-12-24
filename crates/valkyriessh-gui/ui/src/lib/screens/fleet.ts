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

/** Fallback bucket label (#296 slice), mirroring serverCard.groupByLabel's convention:
 *  a host whose group label is missing, null or whitespace-only lands here. */
export const UNASSIGNED_GROUP = 'Unassigned';

/** One group bucket of the fleet drill-down (issue 296): the trimmed group label and
 *  its rows. Rows keep request order — the same rule groupByLabel keeps inside a
 *  section. */
export interface GroupBucket {
  label: string;
  rows: FleetRow[];
}

/** Bucket scan results by the host's trimmed group label, so the matrix can show
 *  per-group health chips and filter down to a group's members. Names unknown to
 *  the map (not saved, or saved without a group) fall into the trailing
 *  "Unassigned" bucket; buckets sort case-insensitively with Unassigned last —
 *  serverCard.groupByLabel's ordering convention. */
export function groupHealth(
  results: HostResultDto[],
  nameToGroup: ReadonlyMap<string, string | null | undefined>
): GroupBucket[] {
  const buckets = new Map<string, FleetRow[]>();
  for (const r of results) {
    const label = nameToGroup.get(r.name)?.trim() || UNASSIGNED_GROUP;
    const bucket = buckets.get(label);
    if (bucket) bucket.push(toRow(r));
    else buckets.set(label, [toRow(r)]);
  }
  return [...buckets]
    .map(([label, rows]) => ({ label, rows }))
    .sort((a, b) => bucketOrder(a.label, b.label));
}

function bucketOrder(a: string, b: string): number {
  if (a === UNASSIGNED_GROUP || b === UNASSIGNED_GROUP) {
    return a === b ? 0 : a === UNASSIGNED_GROUP ? 1 : -1;
  }
  const la = a.toLowerCase();
  const lb = b.toLowerCase();
  return la < lb ? -1 : la > lb ? 1 : 0;
}

/** Severity rank so the chip's dot shows the group's worst core state — an
 *  unreachable host outranks a critical one, both outrank warnings. */
const STATE_SEVERITY: Record<HostStateDto, number> = {
  cancelled: 0,
  healthy: 1,
  warning: 2,
  critical: 3,
  unreachable: 4
};

/** The worst state among bucket rows, or null for an empty bucket. */
export function worstState(rows: FleetRow[]): HostStateDto | null {
  let worst: HostStateDto | null = null;
  for (const r of rows) {
    if (worst === null || STATE_SEVERITY[r.state] > STATE_SEVERITY[worst]) worst = r.state;
  }
  return worst;
}