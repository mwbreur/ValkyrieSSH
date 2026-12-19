import { describe, expect, it } from 'vitest';
import type { FleetReportDto, HealthSnapshotDto, HostResultDto } from '#lib/bindings';
import {
  DASH,
  fleetCounts,
  formatMetric,
  hostStateToStatus,
  hostsInScope,
  scopeSummary,
  stateLabel,
  toRows,
} from './fleet';

function snapshot(over: Partial<HealthSnapshotDto> = {}): HealthSnapshotDto {
  return {
    os: null,
    uptime: null,
    cpuPercent: null,
    memPercent: null,
    diskPercent: null,
    loadavg: null,
    runtimes: [],
    failedServices: [],
    ...over,
  };
}

function result(over: Partial<HostResultDto> & { name: string; state: HostResultDto['state'] }): HostResultDto {
  return { snapshot: null, error: null, ...over };
}

function report(results: HostResultDto[]): FleetReportDto {
  return { elapsedMs: 1234, results };
}

describe('scope mapping (mirrors the backend fleet_targets)', () => {
  const hosts = [
    { name: 'a', tags: [] },
    { name: 'b', tags: ['prod'] },
    { name: 'c', tags: ['prod', 'eu'] },
    { name: 'd', tags: ['dev'] },
  ];

  it('an empty filter covers every saved host, in order', () => {
    expect(hostsInScope(hosts, []).map((h) => h.name)).toEqual(['a', 'b', 'c', 'd']);
  });

  it('any selected tag matches; hosts keep their order', () => {
    expect(hostsInScope(hosts, ['prod', 'dev']).map((h) => h.name)).toEqual(['b', 'c', 'd']);
    expect(hostsInScope(hosts, ['eu']).map((h) => h.name)).toEqual(['c']);
  });

  it('an unknown tag yields an empty scope', () => {
    expect(hostsInScope(hosts, ['nope'])).toHaveLength(0);
  });

  it('the run hint counts what is in scope', () => {
    expect(scopeSummary(hostsInScope(hosts, ['prod']).length)).toBe('Scan 2 hosts');
    expect(scopeSummary(1)).toBe('Scan 1 host');
  });
});

describe('row mapping', () => {
  it('cancelled rows keep the Cancelled state and the neutral dot', () => {
    const [row] = toRows(report([result({ name: 'halted', state: 'cancelled' })]));
    expect(row.state).toBe('cancelled');
    expect(row.status).toBe('off');
    expect(row.label).toBe('cancelled');
    expect(row.detail).toBe('scan cancelled before this host reported');
  });

  it('unreachable rows show their error verbatim and never look degraded', () => {
    const [row] = toRows(
      report([result({ name: 'gone', state: 'unreachable', error: 'connection refused' })])
    );
    expect(row.detail).toBe('connection refused');
    expect(row.cpu).toBe(DASH);
    // A row with no error text still says something, never blank.
    const [bare] = toRows(report([result({ name: 'x', state: 'unreachable' })]));
    expect(bare.detail).toBe('unreachable');
  });

  it('degraded metrics render — not blank, not the error string', () => {
    const [row] = toRows(
      report([
        result({
          name: 'partial',
          state: 'warning',
          snapshot: snapshot({ cpuPercent: 61.4, memPercent: null }),
        }),
      ])
    );
    expect(row.cpu).toBe('61%');
    expect(row.mem).toBe(DASH);
    expect(row.disk).toBe(DASH);
    // Degraded rows carry no error detail — the two failure shapes stay distinct.
    expect(row.detail).toBeNull();
  });

  it('rows keep request order, one per host', () => {
    const rows = toRows(
      report([
        result({ name: 'one', state: 'healthy', snapshot: snapshot() }),
        result({ name: 'two', state: 'cancelled' }),
        result({ name: 'three', state: 'critical', snapshot: snapshot({ diskPercent: 91 }) }),
      ])
    );
    expect(rows.map((r) => r.name)).toEqual(['one', 'two', 'three']);
    expect(rows[2].disk).toBe('91%');
  });
});

describe('counts derivation', () => {
  it('tallies every state and the total from the report', () => {
    const counts = fleetCounts(
      report([
        result({ name: 'a', state: 'healthy' }),
        result({ name: 'b', state: 'warning' }),
        result({ name: 'c', state: 'critical' }),
        result({ name: 'd', state: 'unreachable' }),
        result({ name: 'e', state: 'cancelled' }),
        result({ name: 'f', state: 'healthy' }),
      ])
    );
    expect(counts).toEqual({
      total: 6,
      healthy: 2,
      warning: 1,
      critical: 1,
      unreachable: 1,
      cancelled: 1,
    });
  });

  it('an empty report counts zero everywhere', () => {
    expect(fleetCounts(report([]))).toEqual({
      total: 0,
      healthy: 0,
      warning: 0,
      critical: 0,
      unreachable: 0,
      cancelled: 0,
    });
  });
});

describe('metric formatting + state vocabulary', () => {
  it('null/undefined degrade to the em-dash; zero stays a real value', () => {
    expect(formatMetric(null)).toBe(DASH);
    expect(formatMetric(undefined)).toBe(DASH);
    expect(formatMetric(0)).toBe('0%');
    expect(formatMetric(100)).toBe('100%');
  });

  it('every core state maps onto the StatusDot vocabulary', () => {
    expect(hostStateToStatus('healthy')).toBe('ok');
    expect(hostStateToStatus('warning')).toBe('warn');
    expect(hostStateToStatus('critical')).toBe('crit');
    expect(hostStateToStatus('unreachable')).toBe('crit');
    expect(hostStateToStatus('cancelled')).toBe('off');
    expect(stateLabel('healthy')).toBe('ok');
    expect(stateLabel('warning')).toBe('warn');
    expect(stateLabel('critical')).toBe('crit');
    expect(stateLabel('unreachable')).toBe('down');
    expect(stateLabel('cancelled')).toBe('cancelled');
  });
});