<script lang="ts">
  // The three fixed regions (tech-gui.md §2): sidebar (left), content (one thing),
  // status bar (full-width bottom). Content is passed in; the chrome is fixed. The
  // sidebar column width follows the *effective* collapse (issue 167): manual on desktop,
  // auto-collapsed to the icon rail on phone viewports unless the user explicitly
  // chose otherwise — so a fresh Android install opens usable with no manual step.
  import type { Snippet } from 'svelte';
  import Sidebar from './Sidebar.svelte';
  import StatusBar from './StatusBar.svelte';
  import CommandPalette from './CommandPalette.svelte';
  import SupportModal from './SupportModal.svelte';
  import KeySetupProgress from '#lib/screens/KeySetupProgress.svelte';
  import PassphrasePrompt from '#lib/screens/PassphrasePrompt.svelte';
  import PasswordPrompt from '#lib/screens/PasswordPrompt.svelte';
  import HostKeyPrompt from '#lib/screens/HostKeyPrompt.svelte';
  import UpdateBanner from './UpdateBanner.svelte';
  import { support } from '#lib/stores/support';
  import { get } from 'svelte/store';
  import {
    sidebarEffectiveCollapsed,
    toggleSidebar,
    isCollapseChord,
    isCloseTabChord,
    isStreamerChord
  } from '#lib/stores/ui';
  import { activeEntity } from '#lib/stores/activeEntity';
  import { palette } from '#lib/stores/palette';
  import { dialogs } from '#lib/stores/dialogs';
  import { requestCloseSession } from '#lib/stores/navigation';
  import { isMac } from '#lib/platform';
  import { streamerMode } from '#lib/stores/streamer';

  let { children }: { children: Snippet } = $props();

  // Any overlay open (modal dialog or palette) makes the background inert (issue 199):
  // keyboard and screen-reader users can then no longer reach obscured controls,
  // which is what aria-modal="true" promises but did not deliver. The wrappers are
  // display:contents, so grid layout and paint order are unchanged; inert only
  // removes the subtree from tab order and pointer/screen-reader reach.
  const overlayOpen = $derived($dialogs.length > 0 || $palette.open);

  function onKeydown(e: KeyboardEvent): void {
    if (isCollapseChord(e)) {
      e.preventDefault();
      toggleSidebar();
    } else if (isMac && isCloseTabChord(e)) {
      // As the tab's own close button; never the window, which has ⌘⇧W.
      e.preventDefault();
      // The palette is not a dialog, but it covers the session all the same.
      if (get(palette).open) return;
      const active = get(activeEntity);
      if (get(dialogs).length === 0 && active.kind === 'session') requestCloseSession(active.id);
    } else if (isStreamerChord(e)) {
      e.preventDefault();
      streamerMode.toggle();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- Safe-area padding keeps the app full-screen (webview extends under the Android
     status/nav bars via viewport-fit=cover) while pushing all chrome clear of them;
     env() insets are 0 on desktop, so Windows/macOS/Linux layouts are untouched. -->
<div
  class="app-shell relative grid h-screen grid-rows-[1fr_auto] overflow-hidden bg-bg text-fg transition-[grid-template-columns] duration-200 ease-out pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] pl-[env(safe-area-inset-left)] pr-[env(safe-area-inset-right)] {$sidebarEffectiveCollapsed
    ? 'grid-cols-[var(--rail-w)_1fr]'
    : 'grid-cols-[15rem_1fr]'}"
>
  <!-- Draggable strip under the macOS overlay traffic lights; zero-height elsewhere
       (--titlebar-h, app.css). Sits below the z-40/z-50 overlays so they stay usable. -->
  <div data-tauri-drag-region class="absolute inset-x-0 top-0 z-20 h-[var(--titlebar-h)]"></div>
  <div class="contents" inert={overlayOpen}>
    <Sidebar />
    <main class="col-start-2 row-start-1 min-h-0 min-w-0 overflow-hidden">
      {@render children()}
    </main>
    <StatusBar />
  </div>
  <CommandPalette />
  {#if $support}
    <SupportModal />
  {/if}
  <KeySetupProgress />
  <PassphrasePrompt />
  <HostKeyPrompt />
  <PasswordPrompt />
  <div class="contents" inert={overlayOpen}>
    <UpdateBanner />
  </div>
</div>