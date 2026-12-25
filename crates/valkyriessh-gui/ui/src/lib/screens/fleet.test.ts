import { describe, expect, it } from 'vitest';
import type { FleetReportDto, HealthSnapshotDto, HostResultDto } from '#lib/bindings';
import {
  DASH,
  UNASSIGNED_GROUP,
  fleetCounts,
  fleetCsv,
  formatMetric,
  groupHealth,
  hostStateToStatus,
  hostsInScope,
  scopeSummary,
  stateLabel,
  toExportRows,
  toRows,
  worstState,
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

describe('group health drill-down (issue 296 slice)', () => {
  function groups(pairs: Array<[string, string | null | undefined]>): Map<string, string | null | undefined> {
    return new Map(pairs);
  }

  it('buckets by the trimmed group label; rows keep request order inside a bucket', () => {
    const buckets = groupHealth(
      [
        result({ name: 'b1', state: 'healthy' }),
        result({ name: 'a1', state: 'warning' }),
        result({ name: 'b2', state: 'critical' }),
      ],
      groups([
        ['b1', 'beta'],
        ['a1', 'alpha'],
        ['b2', ' beta ']
      ])
    );
    // Labels sort case-insensitively (groupByLabel convention); the trimmed
    // ' beta ' joins 'beta'; request order survives inside each bucket.
    expect(buckets.map((g) => g.label)).toEqual(['alpha', 'beta']);
    expect(buckets[1].rows.map((r) => r.name)).toEqual(['b1', 'b2']);
  });

  it('bucket totals sum to fleetCounts, state for state', () => {
    const rep = report([
      result({ name: 'h1', state: 'healthy' }),
      result({ name: 'w1', state: 'warning' }),
      result({ name: 'c1', state: 'critical' }),
      result({ name: 'u1', state: 'unreachable', error: 'refused' }),
      result({ name: 'x1', state: 'cancelled' }),
      result({ name: 'h2', state: 'healthy' }),
    ]);
    const buckets = groupHealth(rep.results, groups([['h1', 'ops'], ['w1', 'ops']]));
    const counts = fleetCounts(rep);
    let total = 0;
    const tally = { healthy: 0, warning: 0, critical: 0, unreachable: 0, cancelled: 0 };
    for (const g of buckets) {
      total += g.rows.length;
      for (const r of g.rows) tally[r.state] += 1;
    }
    expect(total).toBe(counts.total);
    expect(tally.healthy).toBe(counts.healthy);
    expect(tally.warning).toBe(counts.warning);
    expect(tally.critical).toBe(counts.critical);
    expect(tally.unreachable).toBe(counts.unreachable);
    expect(tally.cancelled).toBe(counts.cancelled);
  });

  it('names missing from the store — and blank labels — fall into Unassigned, trailing', () => {
    const buckets = groupHealth(
      [
        result({ name: 'ghost', state: 'unreachable' }),
        result({ name: 'known', state: 'healthy' }),
        result({ name: 'blank', state: 'warning' })
      ],
      groups([
        ['known', 'web'],
        ['blank', '   ']
      ])
    );
    // 'ghost' is not in the map at all; 'blank' trims to empty. Both land in the
    // trailing Unassigned bucket, request order kept.
    expect(buckets.map((g) => g.label)).toEqual(['web', UNASSIGNED_GROUP]);
    expect(buckets[1].rows.map((r) => r.name)).toEqual(['ghost', 'blank']);
  });

  it('an empty report buckets to nothing; the chip row stays away', () => {
    expect(groupHealth([], groups([['a', 'ops']]))).toEqual([]);
  });

  it('the chip dot shows the group worst state: unreachable outranks critical', () => {
    const buckets = groupHealth(
      [
        result({ name: 'c', state: 'critical' }),
        result({ name: 'u', state: 'unreachable', error: 'timeout' })
      ],
      groups([['c', 'g'], ['u', 'g']])
    );
    expect(worstState(buckets[0].rows)).toBe('unreachable');
    // A healthy-only group reads healthy; an empty bucket has no state at all.
    const ok = groupHealth([result({ name: 'h', state: 'healthy' })], groups([['h', 'g']]));
    expect(worstState(ok[0].rows)).toBe('healthy');
    expect(worstState([])).toBeNull();
  });
});

describe('status export rows', () => {
  it('a probed host reads online whatever its state; unreachable offline; cancelled unknown', () => {
    const rows = toExportRows(
      report([
        result({ name: 'h', state: 'healthy' }),
        result({ name: 'w', state: 'warning' }),
        result({ name: 'c', state: 'critical' }),
        result({ name: 'u', state: 'unreachable' }),
        result({ name: 'x', state: 'cancelled' })
      ]),
      new Map()
    );
    expect(rows.map((r) => r.status)).toEqual(['online', 'online', 'online', 'offline', 'unknown']);
  });

  it('group, tags and maintenance resolve from the saved host by name', () => {
    const rows = toExportRows(
      report([result({ name: 'known', state: 'healthy' })]),
      new Map([['known', { group: ' ops ', tags: ['prod'], maintenance: true }]])
    );
    expect(rows[0]).toEqual({
      name: 'known',
      group: 'ops',
      tags: ['prod'],
      status: 'online',
      maintenance: true
    });
  });

  it('names the store does not know go Unassigned with no tags and a null flag', () => {
    const rows = toExportRows(report([result({ name: 'ghost', state: 'unreachable' })]), new Map());
    expect(rows[0]).toEqual({
      name: 'ghost',
      group: UNASSIGNED_GROUP,
      tags: [],
      status: 'offline',
      maintenance: null
    });
  });

  it('rows keep request order, one per scanned host; an empty fleet exports none', () => {
    const rows = toExportRows(
      report([result({ name: 'b', state: 'healthy' }), result({ name: 'a', state: 'cancelled' })]),
      new Map()
    );
    expect(rows.map((r) => r.name)).toEqual(['b', 'a']);
    expect(toExportRows(report([]), new Map())).toEqual([]);
  });
});

describe('fleet CSV serialisation', () => {
  const HEADER = 'name,group,tags,status,maintenance';

  it('quotes only cells holding commas, quotes or newlines; inner quotes double', () => {
    const csv = fleetCsv([
      { name: 'host,1', group: 'say "hi"', tags: ['a,b'], status: 'online', maintenance: false }
    ]);
    // A lone tag 'a,b' joins to itself — the comma inside forces quoting.
    expect(csv).toBe(`${HEADER}\n"host,1","say ""hi""","a,b",online,false\n`);
  });

  it('an empty fleet exports the header alone — never an empty string', () => {
    expect(fleetCsv([])).toBe(`${HEADER}\n`);
  });

  it('maintenance prints true/false; an unsaved host leaves the cell blank', () => {
    const csv = fleetCsv([
      { name: 'a', group: 'g', tags: [], status: 'online', maintenance: true },
      { name: 'b', group: 'g', tags: [], status: 'offline', maintenance: false },
      { name: 'c', group: UNASSIGNED_GROUP, tags: [], status: 'unknown', maintenance: null }
    ]);
    expect(csv).toBe(`${HEADER}\na,g,,online,true\nb,g,,offline,false\nc,Unassigned,,unknown,\n`);
  });

  it('unicode names and tags survive untouched', () => {
    const csv = fleetCsv([
      { name: 'srv-α', group: 'ünïcode', tags: ['ホスト', '🚀'], status: 'online', maintenance: true }
    ]);
    expect(csv).toBe(`${HEADER}\nsrv-α,ünïcode,ホスト|🚀,online,true\n`);
  });

  it('a newline inside a cell stays quoted so the row set is unambiguous', () => {
    const csv = fleetCsv([{ name: 'line\nbreak', group: '', tags: [], status: 'online', maintenance: null }]);
    expect(csv).toBe(`${HEADER}\n"line\nbreak",,,online,\n`);
  });
});