<script lang="ts">
  // Fleet health matrix (issue 221, F2 of 189). A manual, read-only scan over the hosts
  // in scope (the dashboard's tag filter), mirroring the TUI screen's semantics: one
  // row per host in request order, degraded metrics as '—', unreachable hosts showing
  // their error verbatim, cancelled rows keeping their state. Desktop gets a table,
  // phones get cards (issues 167/176); clicking a row opens the drill-down detail.
  import { t } from '#lib/i18n';
  import Modal from '#lib/components/Modal.svelte';
  import { Button, Chip, StatusDot } from '#lib/theme';
  import { activeEntity } from '#lib/stores/activeEntity';
  import { dashboardView } from '#lib/stores/dashboardView';
  import { hosts } from '#lib/stores/hosts';
  import { support } from '#lib/stores/support';
  import { fleetScanCancel, fleetScanRun } from '#lib/ipc/commands';
  import type { FleetReportDto, HostDto } from '#lib/bindings';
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

  let report = $state<FleetReportDto | null>(null);
  let running = $state(false);
  let error = $state<string | null>(null);
  /** Index of the drilled-down row within the last report; null = pane closed. */
  let detailIndex = $state<number | null>(null);
  /** Selected group bucket label for the drill-down filter; null = show every row. */
  let groupFilter = $state<string | null>(null);

  const rows = $derived(report ? toRows(report) : []);
  const counts = $derived(report ? fleetCounts(report) : null);
  const inScope = $derived(hostsInScope($hosts, $dashboardView.tagFilter));
  /** Host name -> group label from the hosts store (issue 307 field), first entry wins
 *   per name — the same resolution the backend uses when opening a host by name. */
  const groupByName = $derived.by(() => {
    const map = new Map<string, string | null>();
    for (const h of $hosts) if (!map.has(h.name)) map.set(h.name, h.group ?? null);
    return map;
  });
  const groups = $derived(report ? groupHealth(report.results, groupByName) : []);
  /** Chips appear only when at least one named group exists — the global counts row
 *   stays as-is when the fleet has no groups to show. */
  const hasNamedGroups = $derived(groups.some((g) => g.label !== UNASSIGNED_GROUP));
  const visibleRows = $derived(
    groupFilter === null ? rows : (groups.find((g) => g.label === groupFilter)?.rows ?? [])
  );
  /** Saved-host lookup by name (first entry wins, the backend's own resolution), so an
 *   exported row carries the group, tags and maintenance flag of the host probed. */
  const hostByName = $derived.by(() => {
    const map = new Map<string, HostDto>();
    for (const h of $hosts) if (!map.has(h.name)) map.set(h.name, h);
    return map;
  });
  const detail = $derived(
    report !== null && detailIndex !== null ? (report.results[detailIndex] ?? null) : null
  );

  async function runScan(): Promise<void> {
    running = true;
    error = null;
    try {
      report = await fleetScanRun($dashboardView.tagFilter);
      detailIndex = null;
      groupFilter = null;
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      running = false;
    }
  }

  async function cancelScan(): Promise<void> {
    try {
      await fleetScanCancel();
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    }
  }

  /** Chip click filters to that group's members; the same click shows all rows again. */
  function toggleGroup(label: string): void {
    groupFilter = groupFilter === label ? null : label;
    detailIndex = null;
  }

  /** Download the last scan as a CSV file — pure client-side Blob + anchor click, no
 *   backend command. Empty fleets still download: the header documents the columns. */
  function exportStatus(): void {
    if (report === null) return;
    const csv = fleetCsv(toExportRows(report, hostByName));
    const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = 'fleet-status.csv';
    a.click();
    URL.revokeObjectURL(url);
  }
</script>

<section class="flex min-w-0 flex-col gap-4 p-4 max-sm:gap-3 max-sm:p-3" aria-label={$t('nav.fleet')}>
  <header class="flex flex-wrap items-center gap-x-3 gap-y-2">
    <h1 class="min-w-0 truncate text-lg font-semibold tracking-tight max-sm:text-base">
      {$t('nav.fleet')}
    </h1>
    <p class="text-xs text-muted">
      {report !== null && counts !== null
        ? `${counts.total} hosts · scanned in ${(report.elapsedMs / 1000).toFixed(1)}s`
        : 'Read-only health probe over the hosts in scope.'}
    </p>
    <div class="flex-1"></div>
    {#if running}
      <Button variant="secondary" onclick={cancelScan}>Cancel</Button>
    {:else}
      <Button variant="primary" disabled={inScope.length === 0} onclick={runScan}>
        {scopeSummary(inScope.length)}
      </Button>
    {/if}
    {#if report !== null}
      <Button variant="secondary" title="Download the scanned fleet status as CSV" onclick={exportStatus}>
        Export
      </Button>
    {/if}
  </header>

  {#if error !== null}
    <div class="rounded-lg border border-default bg-surface-inset px-3 py-2 text-sm" role="alert">
      {error}
    </div>
  {/if}

  {#if counts !== null}
    <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
      <span class="inline-flex items-center gap-1.5">
        <StatusDot status="ok" size={7} label="healthy count" />{counts.healthy} ok
      </span>
      <span class="inline-flex items-center gap-1.5">
        <StatusDot status="warn" size={7} label="warning count" />{counts.warning} warn
      </span>
      <span class="inline-flex items-center gap-1.5">
        <StatusDot status="crit" size={7} label="critical count" />{counts.critical} crit
      </span>
      <span class="inline-flex items-center gap-1.5">
        <StatusDot status="off" size={7} label="unreachable count" />{counts.unreachable} down
      </span>
      <span class="inline-flex items-center gap-1.5">
        <StatusDot status="off" size={7} label="cancelled count" />{counts.cancelled} cancelled
      </span>
    </div>
  {/if}

  {#if counts !== null && hasNamedGroups}
    <!-- Group drill-down chips (issue 296 slice): one per bucket, dot = the group's worst
         state. Clicking filters the matrix to that group; clicking again shows all. -->
    <div class="flex flex-wrap items-center gap-2" role="group" aria-label="Group health drill-down">
      {#each groups as g (g.label)}
        {@const worst = worstState(g.rows)}
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus {groupFilter === g.label
            ? 'bg-surface-inset'
            : 'text-muted'}"
          aria-pressed={groupFilter === g.label}
          aria-label={`Group ${g.label}: ${g.rows.length} host${g.rows.length === 1 ? '' : 's'}`}
          title={`Filter the matrix to group ${g.label}`}
          onclick={() => toggleGroup(g.label)}
        >
          {#if worst !== null}
            <StatusDot status={hostStateToStatus(worst)} size={7} label={`${g.label} worst: ${stateLabel(worst)}`} />
          {/if}
          <span class="max-w-[10rem] truncate">{g.label}</span>
          <span class="tabular-nums text-muted">{g.rows.length}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#if report === null && !running}
    {#if $hosts.length === 0}
      <div class="flex flex-col items-start gap-2 rounded-lg border border-default bg-surface p-4 text-sm">
        <p class="font-medium">No hosts configured yet</p>
        <p class="text-muted">
          Add a server on the Dashboard (or import your SSH config) before running a fleet health scan.
        </p>
        <div class="mt-1 flex flex-wrap gap-2">
          <Button variant="primary" onclick={() => activeEntity.selectDashboard()}>Go to Dashboard</Button>
          <Button variant="secondary" onclick={() => support.open()}>Diagnostics &amp; Support</Button>
        </div>
      </div>
    {:else if inScope.length === 0}
      <div class="flex flex-col items-start gap-2 rounded-lg border border-default bg-surface p-4 text-sm">
        <p class="font-medium">No hosts match the active dashboard tag filter</p>
        <p class="text-muted">
          Clear the tag filter to scan all {$hosts.length} configured host{$hosts.length === 1 ? '' : 's'}.
        </p>
        <Button variant="secondary" onclick={() => dashboardView.clearTags()}>Clear tag filters</Button>
      </div>
    {:else}
      <div class="flex flex-col items-start gap-2 text-sm text-muted">
        <p>
          No scan yet. Run one to probe every host in scope — a degraded host shows {DASH} per
          missing section, an unreachable one shows its error.
        </p>
        <button
          type="button"
          class="text-xs underline transition hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
          onclick={() => support.open()}
        >
          Need to troubleshoot connectivity? Open Diagnostics &amp; Support bundle
        </button>
      </div>
    {/if}
  {/if}

  {#if report !== null}
    <!-- Desktop: the matrix table (TUI column set: Host | State | CPU | Mem | Disk). -->
    <div class="max-sm:hidden overflow-x-auto rounded-lg border border-default">
      <table class="w-full text-sm">
        <thead>
          <tr class="border-b border-default text-left text-xs uppercase tracking-wider text-muted">
            <th class="px-3 py-2 font-medium">Host</th>
            <th class="px-3 py-2 font-medium">State</th>
            <th class="px-3 py-2 font-medium">CPU</th>
            <th class="px-3 py-2 font-medium">Mem</th>
            <th class="px-3 py-2 font-medium">Disk</th>
          </tr>
        </thead>
        <tbody>
          {#each visibleRows as row (row.name)}
            <tr
              class="cursor-pointer border-b border-default last:border-b-0 hover:bg-surface-inset"
              class:bg-surface-inset={detail !== null && detail.name === row.name}
              onclick={() => (detailIndex = rows.findIndex((r) => r.name === row.name))}
            >
              <td class="max-w-[14rem] truncate px-3 py-2 font-medium">{row.name}</td>
              <td class="px-3 py-2">
                <span class="inline-flex items-center gap-2">
                  <StatusDot status={row.status} size={8} label="{row.name}: {row.state}" />
                  {row.label}
                </span>
              </td>
              <td class="px-3 py-2 tabular-nums">{row.cpu}</td>
              <td class="px-3 py-2 tabular-nums">{row.mem}</td>
              <td class="px-3 py-2 tabular-nums">{row.disk}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <!-- Phones: one card per host, ~44px touch targets (issue 167). -->
    <ul class="flex flex-col gap-2 sm:hidden">
      {#each visibleRows as row (row.name)}
        <li>
          <button
            type="button"
            class="flex min-h-11 w-full items-center gap-3 rounded-lg border border-default bg-surface px-3 py-2 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
            class:bg-surface-inset={detail !== null && detail.name === row.name}
            onclick={() => (detailIndex = rows.findIndex((r) => r.name === row.name))}
          >
            <StatusDot status={row.status} size={8} label="{row.name}: {row.state}" />
            <span class="min-w-0 flex-1 truncate text-sm font-medium">{row.name}</span>
            <span class="text-xs tabular-nums text-muted">{row.cpu} · {row.mem} · {row.disk}</span>
            <span class="shrink-0 text-xs text-faint">{row.label}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if detail !== null}
    <Modal label="Fleet detail — {detail.name}" onClose={() => (detailIndex = null)}>
      <div class="flex min-w-0 flex-col gap-3">
        <div class="flex items-center gap-2">
          <StatusDot status={hostStateToStatus(detail.state)} size={9} label="{detail.name}: {detail.state}" />
          <h2 class="min-w-0 truncate text-sm font-semibold">{detail.name}</h2>
          <span class="shrink-0 text-xs text-muted">{stateLabel(detail.state)}</span>
        </div>

        {#if detail.state === 'unreachable'}
          <!-- Unreachable shows its error; it must never look like a degraded row. -->
          <p class="text-sm">✕ {detail.error ?? 'unreachable'}</p>
        {:else if detail.state === 'cancelled'}
          <p class="text-sm text-muted">Scan cancelled before this host reported.</p>
        {:else if detail.snapshot !== null}
          {@const snap = detail.snapshot}
          <dl class="grid grid-cols-2 gap-x-4 gap-y-2 text-sm max-[360px]:grid-cols-1">
            <div class="flex min-w-0 flex-col">
              <dt class="text-[11px] font-medium uppercase tracking-wider text-muted">OS</dt>
              <dd class="truncate">{snap.os ?? DASH}</dd>
            </div>
            <div class="flex min-w-0 flex-col">
              <dt class="text-[11px] font-medium uppercase tracking-wider text-muted">Uptime</dt>
              <dd class="truncate">{snap.uptime ?? DASH}</dd>
            </div>
            <div class="flex min-w-0 flex-col">
              <dt class="text-[11px] font-medium uppercase tracking-wider text-muted">CPU</dt>
              <dd class="tabular-nums">{formatMetric(snap.cpuPercent)}</dd>
            </div>
            <div class="flex min-w-0 flex-col">
              <dt class="text-[11px] font-medium uppercase tracking-wider text-muted">Memory</dt>
              <dd class="tabular-nums">{formatMetric(snap.memPercent)}</dd>
            </div>
            <div class="flex min-w-0 flex-col">
              <dt class="text-[11px] font-medium uppercase tracking-wider text-muted">Disk</dt>
              <dd class="tabular-nums">{formatMetric(snap.diskPercent)}</dd>
            </div>
            <div class="flex min-w-0 flex-col">
              <dt class="text-[11px] font-medium uppercase tracking-wider text-muted">Load</dt>
              <dd class="truncate tabular-nums">{snap.loadavg ?? DASH}</dd>
            </div>
          </dl>
          {#if snap.runtimes.length > 0}
            <div class="flex flex-wrap gap-1.5">
              {#each snap.runtimes as rt (rt)}
                <Chip>{rt}</Chip>
              {/each}
            </div>
          {/if}
          {#if snap.failedServices.length > 0}
            <div class="flex min-w-0 flex-col gap-1">
              <span class="text-[11px] font-medium uppercase tracking-wider text-muted">Failed units</span>
              {#each snap.failedServices as unit (unit)}
                <span class="truncate text-sm">{unit}</span>
              {/each}
            </div>
          {/if}
        {:else}
          <p class="text-sm text-muted">No probe data for this host.</p>
        {/if}
      </div>
    </Modal>
  {/if}
</section>