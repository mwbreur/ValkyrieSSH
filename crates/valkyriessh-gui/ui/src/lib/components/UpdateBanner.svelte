<script lang="ts">
  // Update banner (tech-gui.md §4.3, issue 398). Floats above the status bar whenever an
  // update is available — from the startup `update-available` event or a manual check.
  // Primary action triggers the signed in-app updater (`installUpdate`), with a manual
  // release-page download link kept alongside as fallback/rollback. Skip persists the
  // version to the shared config; Dismiss hides it for this session only.
  import { Icon } from '#lib/theme';
  import { availableUpdate, dismissUpdate } from '#lib/stores/update';
  import { installUpdate, loadUpdateConfig, saveUpdateConfig } from '#lib/ipc/commands';
  import { openExternal } from '#lib/ipc/openExternal';
  import { lastError } from '#lib/stores/notifications';

  const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));
  let busy = $state(false);
  let installing = $state(false);

  async function install(): Promise<void> {
    busy = true;
    installing = true;
    try {
      await installUpdate();
    } catch (e) {
      lastError.set(message(e));
    } finally {
      installing = false;
      busy = false;
    }
  }

  async function download(url: string): Promise<void> {
    try {
      await openExternal(url);
    } catch (e) {
      lastError.set(message(e));
    }
  }

  // Persist the skip against the current config so `check_on_startup` is preserved.
  async function skip(version: string): Promise<void> {
    busy = true;
    try {
      const config = await loadUpdateConfig();
      await saveUpdateConfig({ ...config, skipVersion: version });
      dismissUpdate();
    } catch (e) {
      lastError.set(message(e));
    } finally {
      busy = false;
    }
  }

  const action =
    'max-w-full rounded-full px-3 py-1.5 text-sm transition disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:px-2 max-[480px]:py-1 max-[480px]:text-xs max-[320px]:px-1.5';
</script>

{#if $availableUpdate}
  {@const info = $availableUpdate}
  <!-- Bottom offsets ride on the safe-area inset so the banner clears the gesture bar when the webview runs edge-to-edge; env() is 0 on desktop, so those layouts are untouched. -->
  <div class="pointer-events-none fixed inset-x-0 bottom-[calc(env(safe-area-inset-bottom)+3.5rem)] z-40 flex justify-center px-4 max-sm:bottom-[calc(env(safe-area-inset-bottom)+2.25rem)] max-sm:px-1 max-[480px]:bottom-[calc(env(safe-area-inset-bottom)+1.75rem)] max-[480px]:px-0.5">
    <div
      class="pointer-events-auto flex w-full max-w-xl min-w-0 flex-wrap items-center gap-3 rounded-2xl border border-default bg-surface-raised px-4 py-3 shadow-soft max-sm:max-w-full max-sm:gap-2 max-sm:rounded-xl max-sm:px-2 max-sm:py-2 max-[480px]:max-h-[calc(100dvh-env(safe-area-inset-top)-env(safe-area-inset-bottom)-2.25rem)] max-[480px]:gap-1 max-[480px]:overflow-y-auto max-[480px]:rounded-lg max-[480px]:p-1.5"
      role="status"
    >
      <span class="shrink-0 text-muted max-[320px]:hidden"><Icon name="download" size={18} /></span>
      <div class="min-w-0 flex-1 max-[480px]:basis-full">
        <p class="break-words text-sm font-medium max-[480px]:text-xs">Update available — v{info.version}</p>
        <p class="truncate text-xs text-muted">A newer ValkyrieSSH release is ready.</p>
      </div>
      <div class="ml-auto flex min-w-0 max-w-full shrink-0 flex-wrap items-center gap-1.5 max-[480px]:ml-0 max-[480px]:w-full max-[480px]:justify-end max-[480px]:gap-1">
        <button
          type="button"
          class="{action} bg-accent text-accent-fg hover:opacity-90"
          disabled={busy}
          onclick={install}
        >
          {installing ? 'Installing…' : 'Install & restart'}
        </button>
        <button
          type="button"
          class="{action} border border-default text-muted hover:bg-surface-inset hover:text-fg"
          disabled={busy}
          onclick={() => download(info.url)}
        >
          Release page
        </button>
        <button
          type="button"
          class="{action} text-muted hover:bg-surface-inset hover:text-fg"
          disabled={busy}
          onclick={() => skip(info.version)}
        >
          Skip
        </button>
        <button
          type="button"
          class="grid h-8 w-8 place-items-center rounded-full text-muted transition hover:bg-surface-inset hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus max-[480px]:h-6 max-[480px]:w-6"
          title="Dismiss"
          aria-label="Dismiss update notice"
          onclick={dismissUpdate}
        >
          <Icon name="close" size={15} />
        </button>
      </div>
    </div>
  </div>
{/if}
