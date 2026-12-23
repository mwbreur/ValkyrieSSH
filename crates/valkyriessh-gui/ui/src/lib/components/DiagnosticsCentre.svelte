<script lang="ts">
  // Issue #294: application-wide health centre on the Settings screen. Every
  // check is read-only metadata assembled in Rust (version, cloud-sync config
  // validity, background state, last recorded run, vault and key flags); the UI
  // renders verdict + hint verbatim and never re-derives remediation text. The
  // support bundle export writes a redacted JSON beside the logs — no secret or
  // payload bytes ever leave the process; host names/addresses join only when
  // the user ticks the box, and the returned path is shown so it can be reviewed
  // before attaching to an issue.
  import { onMount } from 'svelte';
  import { Surface, Icon } from '#lib/theme';
  import { diagnosticsCentre, exportSupportBundle } from '#lib/ipc/commands';
  import { lastError } from '#lib/stores/notifications';
  import type { DiagnosticsCentreDto, SupportBundleDto } from '#lib/bindings';

  let centre = $state<DiagnosticsCentreDto | null>(null);
  let busy = $state(false);
  let includeHosts = $state(false);
  let exported = $state<SupportBundleDto | null>(null);

  async function load(): Promise<void> {
    busy = true;
    try {
      centre = await diagnosticsCentre();
    } catch (err) {
      lastError.set(err instanceof Error ? err.message : String(err));
    } finally {
      busy = false;
    }
  }

  async function exportBundle(): Promise<void> {
    busy = true;
    try {
      exported = await exportSupportBundle(includeHosts);
    } catch (err) {
      lastError.set(err instanceof Error ? err.message : String(err));
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void load();
  });
</script>

<Surface class="p-5 max-sm:p-3 max-[480px]:p-2 max-[320px]:p-1.5">
  <div class="mb-3 flex min-w-0 flex-wrap items-center justify-between gap-3">
    <h2 class="text-sm font-semibold">Diagnostics centre</h2>
    <button
      type="button"
      class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
      disabled={busy}
      onclick={load}
    >
      <Icon name="refresh" size={14} />
      Refresh
    </button>
  </div>

  {#if centre}
    <ul class="flex flex-col gap-2">
      {#each centre.checks as check (check.name)}
        <li class="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-1 text-sm">
          <span
            class="inline-block h-2 w-2 rounded-full {check.ok ? 'bg-status-ok' : 'bg-status-warn'}"
            aria-label={check.ok ? 'ok' : 'needs attention'}
          ></span>
          <span class="font-medium">{check.name}</span>
          <span class="min-w-0 break-words text-muted">{check.detail}</span>
          {#if check.causeHint}
            <span class="min-w-0 break-words text-xs text-muted">{check.causeHint}</span>
          {/if}
        </li>
      {/each}
    </ul>

    <div class="mt-4 flex min-w-0 flex-wrap items-center gap-3">
      <label class="flex items-center gap-2 text-sm text-muted">
        <input type="checkbox" bind:checked={includeHosts} />
        Include host names/addresses (no credentials, ever)
      </label>
      <button
        type="button"
        class="inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-full border border-strong px-4 py-1.5 text-sm text-fg transition hover:bg-accent hover:text-accent-fg disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
        disabled={busy}
        onclick={exportBundle}
      >
        <Icon name="download" size={14} />
        Export support bundle
      </button>
    </div>

    {#if exported}
      <p class="mt-3 break-all text-xs text-muted">
        Saved: <span class="select-text">{exported.path}</span>
        ({exported.bytes} bytes{exported.includeHosts ? ', ' + exported.hostCount + ' hosts' : ''}) — review before attaching anywhere.
      </p>
    {/if}
  {:else if busy}
    <p class="text-sm text-muted">Checking…</p>
  {/if}
</Surface>