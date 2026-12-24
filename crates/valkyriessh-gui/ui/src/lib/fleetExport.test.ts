import { describe, expect, it } from 'vitest';
import type { ConnectionStatusDto, HostDto, MetricsDto } from '#lib/bindings';
import { buildFleetRows, fleetToCsv, fleetToJson } from './fleetExport';
import { deriveHostSummary } from './stores/hostSummary';

function host(name: string, extra: Partial<HostDto> = {}): HostDto {
  return { name, hostname: '10.0.0.1', user: 'root', port: 22, tags: [], source: 'manual', hasKey: false, monitoring: 'ssh', localForwards: [], tunnelAutostart: false, forwardAgent: false, ...extra };
}

function metrics(partial: Partial<MetricsDto>): MetricsDto {
  return { topProcesses: [], ageSeconds: 0, ...partial };
}

const CONNECTED: ConnectionStatusDto = { kind: 'connected' };
const FAILED: ConnectionStatusDto = { kind: 'failed', message: 'refused' };

describe('buildFleetRows', () => {
  it('mirrors the summary partition exactly', () => {
    const list = [
      host('ok', { group: 'edge', tags: ['prod'], favourite: true }),
      host('hot'),
      host('down'),
      host('never-probed')
    ];
    const statuses = new Map<string, ConnectionStatusDto>([['ok', CONNECTED], ['hot', CONNECTED], ['down', FAILED]]);
    const metricsMap = new Map([
      ['hot', metrics({ cpuPercent: 95 })],
      ['ok', metrics({ cpuPercent: 10 })]
    ]);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const thresholds = { hot: { cpu: { warn: 80, ignore: false } } } as any;
    const rows = buildFleetRows(list, statuses, metricsMap, thresholds);
    const summary = deriveHostSummary(list, statuses, metricsMap, thresholds);
    expect(rows.map((row) => row.state)).toEqual(['online', 'alert', 'offline', 'offline']);
    expect(summary.online).toBe(1);
    expect(summary.alert).toBe(1);
    expect(summary.offline).toBe(2);
  });

  it('drops stale metrics for reachability hosts', () => {
    const rows = buildFleetRows([host('tcp', { monitoring: 'tcpPort' })], new Map([['tcp', CONNECTED]]), new Map([['tcp', metrics({ cpuPercent: 99 })]]));
    expect(rows[0].state).toBe('online');
    expect(rows[0].cpu).toBeNull();
  });

  it('carries identity fields through verbatim', () => {
    const rows = buildFleetRows([host('a', { hostname: 'db.internal', user: 'ops', port: 2222, group: 'data', tags: ['x', 'y'], favourite: true })], new Map(), new Map());
    expect(rows[0]).toMatchObject({ hostname: 'db.internal', user: 'ops', port: 2222, group: 'data', tags: 'x|y', favourite: true });
  });
});

describe('fleetToCsv', () => {
  it('emits a header row plus one line per host', () => {
    const rows = buildFleetRows([host('a')], new Map(), new Map());
    const csv = fleetToCsv(rows);
    const lines = csv.trimEnd().split('\n');
    expect(lines[0]).toBe('name,hostname,user,port,group,tags,favourite,state,cpu,ram,disk,gpu,vram,uptime,ageSeconds');
    expect(lines).toHaveLength(2);
  });

  it('quotes fields containing commas or quotes', () => {
    const rows = buildFleetRows([host('we,ird', { tags: ['say "hi"'] })], new Map(), new Map());
    const csv = fleetToCsv(rows);
    expect(csv).toContain('"we,ird"');
    expect(csv).toContain('"say ""hi"""');
  });

  it('renders null metrics and uptime as empty fields', () => {
    const rows = buildFleetRows([host('a')], new Map(), new Map());
    const line = fleetToCsv(rows).trimEnd().split('\n')[1];
    expect(line.endsWith(',')).toBe(true); // trailing empties: cpu..ageSeconds all blank
  });
});

describe('fleetToJson', () => {
  it('round-trips every row', () => {
    const rows = buildFleetRows([host('a', { tags: ['t'] }), host('b')], new Map([['a', CONNECTED]]), new Map());
    const parsed = JSON.parse(fleetToJson(rows));
    expect(parsed).toHaveLength(2);
    expect(parsed[0]).toMatchObject({ name: 'a', state: 'online', tags: 't' });
  });
});
