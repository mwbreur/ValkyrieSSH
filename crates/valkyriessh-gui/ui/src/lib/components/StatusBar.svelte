<script lang="ts">
  // Bottom region (tech-gui.md §2): context + host summary, and where background
  // errors surface (§3.5). The summary counts total / online / alert / offline
  // (§4.1); colour lives only in the status dots, per the brandbook.
  import { lastError } from '#lib/stores/notifications';
  import { hostSummary } from '#lib/stores/hostSummary';
  import { hosts } from '#lib/stores/hosts';
  import { statuses } from '#lib/stores/statuses';
  import { metrics } from '#lib/stores/metrics';
  import { metricThresholds } from '#lib/stores/metricThresholds';
  import { buildFleetRows, fleetToCsv, fleetToJson } from '#lib/fleetExport';
  import { maskText, streamerMode } from '#lib/stores/streamer';
  import { streamerChordLabel } from '#lib/stores/ui';
  import { Icon, StatusDot } from '#lib/theme';

  const streamerLabel = 'Streamer mode is on';

  /** Exportable fleet status (issue 296): the live rows serialised and downloaded. */
  function exportFleet(format: 'csv' | 'json') {
    const rows = buildFleetRows($hosts, $statuses, $metrics, $metricThresholds);
    const stamp = new Date().toISOString().slice(0, 10);
    const text = format === 'csv' ? fleetToCsv(rows) : fleetToJson(rows);
    const blob = new Blob([text], { type: format === 'csv' ? 'text/csv' : 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `fleet-status-${stamp}.${format}`;
    link.click();
    URL.revokeObjectURL(url);
  }
</script>

<footer
  class="col-span-2 col-start-1 row-start-2 flex min-w-0 items-center justify-between gap-4 border-t border-default bg-surface px-5 py-2 text-xs text-muted max-sm:gap-2 max-sm:px-2 max-sm:py-1 max-[480px]:px-1 max-[320px]:gap-1 max-[320px]:px-0.5"
>
  {#if $lastError}
    {@const text = $maskText($lastError)}
    <!-- A long error (a hint to act on) is cut to one line; hover shows all of it. -->
    <span class="min-w-0 truncate text-status-crit" title={text}>{text}</span>
  {:else}
    <span class="min-w-0 truncate">Ready</span>
  {/if}
  <div class="flex min-w-0 shrink-0 items-center gap-3 max-sm:gap-1.5 max-[320px]:gap-1">
    {#if $streamerMode}
      <!-- Always in view, so nobody records believing addresses are hidden when they
           are not, or forgets the mode is on. No box or padding: the bar keeps its height. -->
      <span
        class="flex text-fg"
        role="img"
        title="{streamerLabel} ({streamerChordLabel})"
        aria-label={streamerLabel}
      >
        <Icon name="eye" size={14} />
      </span>
    {/if}
    <span class="max-[480px]:sr-only">{$hostSummary.total} {$hostSummary.total === 1 ? 'host' : 'hosts'}</span>
    <span class="flex items-center gap-1.5">
      <StatusDot status="ok" label="online" /><span class="max-[480px]:sr-only">{$hostSummary.online} online</span>
    </span>
    <span class="flex items-center gap-1.5">
      <StatusDot status="warn" label="alert" /><span class="max-[480px]:sr-only">{$hostSummary.alert} alert</span>
    </span>
    <span class="flex items-center gap-1.5">
      <StatusDot status="off" label="offline" /><span class="max-[480px]:sr-only">{$hostSummary.offline} offline</span>
    </span>
    <button class="hover:text-fg" aria-label="Export fleet status as CSV" title="Export fleet status as CSV" on:click={() => exportFleet('csv')}>CSV</button>
    <button class="hover:text-fg" aria-label="Export fleet status as JSON" title="Export fleet status as JSON" on:click={() => exportFleet('json')}>JSON</button>
  </div>
</footer>
